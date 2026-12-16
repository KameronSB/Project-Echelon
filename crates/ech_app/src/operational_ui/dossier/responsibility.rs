//! Dossier map links. A link can only accent its original committed generation.
use super::*;
use ech_sim::{
    ArmyFrontageStatus, DefensiveOperation, DefensiveThreatKind, FrontComponentId,
    FrontLineOrderId, FrontageRole, GameState, OffensiveLifecycle, OffensivePlanBlockReason,
    OperationalProgress, ProgressReason,
};

pub(super) const PAGE_SIZE: usize = 3;

pub(super) struct Row {
    pub(super) name: String,
    pub(super) detail: String,
    pub(super) focus: Option<Focus>,
    pub(super) inspect: Option<CorpsLink>,
    pub(super) mission: Option<ech_sim::FrontageMissionKind>,
    pub(super) assigned_mission: Option<ech_sim::FrontageMissionId>,
}

#[derive(Clone, Copy)]
pub(super) struct CorpsLink {
    source: FrontLineOrderId,
    pub(super) corps: FormationId,
}

impl CorpsLink {
    pub(super) fn current(self, sim: &SimulationResource, owner: FormationId) -> bool {
        let game = sim.state();
        game.army_delegation(self.source).is_some_and(|army| {
            army.army == owner
                && army.children.contains_key(&self.corps)
                && Subject::Formation(self.corps).owned(sim)
        })
    }
}

pub(super) fn page<T>(rows: &[T], requested: usize) -> &[T] {
    let first = requested.min(last_page(rows.len())) * PAGE_SIZE;
    &rows[first..(first + PAGE_SIZE).min(rows.len())]
}

pub(super) fn last_page(count: usize) -> usize {
    count.saturating_sub(1) / PAGE_SIZE
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Target {
    Component(FrontComponentId),
    Corps(FormationId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Focus {
    pub(super) target: Target,
    pub(super) source: FrontLineOrderId,
    pub(super) generation: u64,
    delegation: Option<u64>,
}

impl Focus {
    pub(super) fn for_mission(
        game: &GameState,
        mission: &ech_sim::FrontageMission,
    ) -> Option<Self> {
        let request = mission.request;
        let topology = game.committed_frontage_topology(request.source)?;
        let component = topology.component(request.component)?;
        (topology.generation == request.generation && component.edges == mission.edges).then(|| {
            Self {
                target: Target::Component(request.component),
                source: request.source,
                generation: request.generation,
                delegation: game
                    .army_delegation(request.source)
                    .map(|army| army.revision),
            }
        })
    }

    pub(super) fn current(self, sim: &SimulationResource, owner: FormationId) -> bool {
        let game = sim.state();
        let Some(line) = game.front_line_order_for_formation(owner) else {
            return false;
        };
        if line.id() != self.source || !sim.can_command_faction(line.owning_faction()) {
            return false;
        }
        let Some(front) = game.committed_frontage_topology(self.source) else {
            return false;
        };
        let army = game.army_delegation(self.source);
        front.generation == self.generation
            && front.unresolved.is_none()
            && !front.components.is_empty()
            && self.delegation == army.map(|a| a.revision)
            && match self.target {
                Target::Component(id) => front.component(id).is_some(),
                Target::Corps(id) => {
                    army.is_some_and(|a| current_scope(game, a, id, self.generation).is_some())
                }
            }
    }
}

fn current_scope(
    game: &GameState,
    army: &ech_sim::ArmyDelegation,
    id: FormationId,
    generation: u64,
) -> Option<usize> {
    let edges = army.scopes.get(&id)?;
    let child = game.committed_frontage_topology(*army.children.get(&id)?)?;
    (army.scope_generation == Some(generation)
        && !edges.is_empty()
        && child.unresolved.is_none()
        && child.components.len() == 1
        && &child.primary_component()?.edges == edges)
        .then_some(edges.len())
}

#[derive(Component, Default)]
pub(in crate::operational_ui) struct FocusButton(pub(super) Option<Focus>);

#[derive(Component, Default)]
pub(in crate::operational_ui) struct InspectCorps(pub(super) Option<CorpsLink>);

pub(crate) fn component_name(kind: FrontageRole) -> &'static str {
    match kind {
        FrontageRole::Primary => "Primary",
        FrontageRole::HostilePocket => "Hostile pocket",
        FrontageRole::FriendlyPocket => "Friendly pocket",
        FrontageRole::SecondaryOpen => "Secondary front",
        FrontageRole::Unclassified => "Unclassified contact",
    }
}

/// Describe what has actually happened. A moving lane cannot vouch for
/// another Corps, and a blocked route is not withdrawal permission.
pub(super) fn assessment(p: &OperationalProgress) -> &'static str {
    use ProgressReason as R;
    // A retained order or battle can outlive the projection it came from.
    let available = p
        .lanes
        .iter()
        .filter(|lane| {
            lane.phase == ech_sim::OffensiveExecutionPhase::Active
                && lane.block.is_none()
                && !matches!(
                    lane.lifecycle,
                    OffensiveLifecycle::Culminated | OffensiveLifecycle::Reorganising
                )
        })
        .count();
    match p.reason {
        R::Completed if p.held < p.objectives => "Ground lost since completion",
        R::Completed => "Completed",
        R::Planned => "Awaiting orders",
        R::Paused => "Paused",
        _ if available == 0 && p.pending > 0 => "Waiting",
        _ if available == 0 && p.lanes.iter().any(|lane| lane.block.is_some()) => "Blocked",
        _ if available > 0
            && (p.lanes.len() < p.delegated
                || p.lanes.iter().any(|lane| {
                    !lane.held_back
                        && lane.phase != ech_sim::OffensiveExecutionPhase::Completed
                        && (lane.block.is_some()
                            || lane.phase == ech_sim::OffensiveExecutionPhase::Paused
                            || matches!(
                                lane.lifecycle,
                                OffensiveLifecycle::Culminated | OffensiveLifecycle::Reorganising
                            ))
                })) =>
        {
            "Partial"
        }
        R::Combat | R::Advancing => "Continuing",
        R::Recovering => "Recovering",
        R::Waiting => "Waiting",
        R::Stalled => "Stalled",
        R::Supply
        | R::StrongerDefence
        | R::Protected
        | R::NoEligibleAttackers
        | R::NoParticipants
        | R::Topology
        | R::SplitFront
        | R::FailedContacts
        | R::ExploitationLimit
        | R::UnsupportedObjective => "Blocked",
    }
}

pub(crate) fn priority(d: &DefensiveOperation) -> String {
    let Some(t) = d.priority_threat() else {
        return if d.suspended {
            "Defence suspended"
        } else {
            "No current alert"
        }
        .to_owned();
    };
    let label = match t.kind {
        DefensiveThreatKind::Approach => "enemy approaching",
        DefensiveThreatKind::Continuity => "exposed flank",
        DefensiveThreatKind::Pressure => "local pressure",
        DefensiveThreatKind::CoverageGap => "coverage gap",
        DefensiveThreatKind::Depleted => "depleted guard",
        DefensiveThreatKind::Penetration => "breakthrough",
    };
    format!(
        "{:?} · {label} ({}, {})",
        t.severity,
        t.anchor.q(),
        t.anchor.r()
    )
}

pub(super) fn defence(d: &DefensiveOperation) -> String {
    use ech_sim::DefensivePolicy;
    let policy = match d.intent.policy {
        DefensivePolicy::Hold => "Hold",
        DefensivePolicy::PreserveLine => "Preserve line",
        DefensivePolicy::AllowLocalWithdrawal => "Local withdrawal allowed",
    };
    let mut text = format!(
        "{policy}  ·  {} Bn\n{}\n{} reinforcing  ·  {} unmet\nReserve power {} / {} target",
        d.participants.len(),
        priority(d),
        d.active_reinforcements(),
        d.unmet_threats(),
        d.reserve_available_power,
        d.reserve_target_power
    );
    if let Some(t) = d.priority_threat()
        && let Some(risk) = d.continuity.get(&t.anchor)
        && risk.quiet_since.is_none()
        && !risk.rear_connection
    {
        text.push_str("\nLocal rear link at risk");
    }
    text
}

pub(super) fn describe(
    sheet: &mut Sheet,
    game: &GameState,
    source: FrontLineOrderId,
    progress: Option<&OperationalProgress>,
) {
    let army = game.army_delegation(source);
    let topology = game.committed_frontage_topology(source);
    if let Some(topology) = topology {
        if let Some(reason) = topology.unresolved {
            sheet.row("Blocked", crate::frontline::unresolved_reason_text(reason));
        } else {
            for scope in game.frontage_responsibilities(source) {
                let name = format!("{} · {} edges", component_name(scope.kind), scope.edges);
                if scope.kind == FrontageRole::Primary {
                    sheet.row("Responsibility", format!("{name}\n{}", scope.reason));
                    continue;
                }
                let mission = game.frontage_missions().find(|mission| {
                    mission.request.source == source
                        && mission.request.component == scope.component
                        && mission.status.retains_duty()
                });
                let detail = if let Some(mission) = mission {
                    format!(
                        "{} · {} · {} Bn",
                        unit_inspector::formation_label(game, Some(mission.request.owner)),
                        super::directives::kind_label(mission.request.kind),
                        mission.participants.len(),
                    )
                } else {
                    format!("{} assigned · {}", scope.assigned, scope.reason)
                };
                sheet.responsibilities.push(Row {
                    name,
                    detail,
                    assigned_mission: mission.map(|mission| mission.id),
                    focus: Some(Focus {
                        target: Target::Component(scope.component),
                        source,
                        generation: topology.generation,
                        delegation: army.map(|d| d.revision),
                    }),
                    inspect: None,
                    mission: match scope.kind {
                        FrontageRole::HostilePocket => Some(ech_sim::FrontageMissionKind::Contain),
                        FrontageRole::SecondaryOpen => {
                            Some(ech_sim::FrontageMissionKind::HoldSecondary)
                        }
                        _ => None,
                    },
                });
            }
        }
    } else {
        let detail = if game.last_committed_frontage_presentation(source).is_some() {
            "Update pending. The map retains the last committed geometry as history."
        } else {
            "Update pending. Awaiting the first committed geometry."
        };
        sheet.row("Responsibility", detail);
    }
    let Some(army) = army else {
        if game.offensive_plan_for_source(source).is_some()
            && let Some(record) = game.defensive_operation(source)
        {
            sheet.row("Defence", defence(record));
        }
        return;
    };
    let audit = game.army_frontage_audit(source);
    let status = audit.as_ref().map(|a| a.status);
    let summary = match status {
        Some(ArmyFrontageStatus::Complete) => "Primary sectors current",
        Some(ArmyFrontageStatus::Fallback) => "Fallback active",
        Some(ArmyFrontageStatus::ProjectionPending) => "Sector update pending",
        Some(ArmyFrontageStatus::Unresolved) => "Unresolved frontline",
        Some(ArmyFrontageStatus::MultiComponent) => "No supported primary partition",
        Some(ArmyFrontageStatus::DelegationGap) => "Incomplete primary partition",
        None => "Sector audit unavailable",
    };
    sheet.row(
        "Delegation",
        format!("{} Corps · {summary}", army.children.len()),
    );
    let mut children = army.scope_order.clone();
    children.extend(
        army.children
            .keys()
            .filter(|id| !army.scope_order.contains(id))
            .copied(),
    );
    for corps in children {
        let Some(&child) = army.children.get(&corps) else {
            continue;
        };
        let sector = audit
            .as_ref()
            .and_then(|a| a.sectors.iter().find(|s| s.corps == corps));
        let lane = progress.and_then(|p| p.lanes.iter().find(|l| l.owner == corps));
        let span = topology
            .filter(|t| t.unresolved.is_none())
            .and_then(|t| current_scope(game, army, corps, t.generation));
        let current = span.is_some()
            && matches!(
                status,
                Some(ArmyFrontageStatus::Complete | ArmyFrontageStatus::Fallback)
            )
            && sector.is_some_and(|s| !s.edges.is_empty());
        let mut detail = if let Some(sector) = sector.filter(|_| current) {
            format!(
                "{} edges · {} gaps · {} critical",
                sector.edges.len(),
                sector.coverage_gaps,
                sector.critical_gaps
            )
        } else if let Some(count) = span {
            format!("{count} current edges · full partition unavailable")
        } else if sector
            .and_then(|s| s.fallback_phase)
            .is_some_and(ech_sim::FallbackPhase::holds_responsibility)
        {
            "Fallback · forward sector released".to_owned()
        } else if status == Some(ArmyFrontageStatus::ProjectionPending)
            && army
                .retained_scopes
                .get(&corps)
                .is_some_and(|s| !s.is_empty())
        {
            "Sector pending · previous allocation is historical".to_owned()
        } else {
            "No current sector to highlight".to_owned()
        };
        if let Some(lane) = lane {
            if let Some(block) = lane.block {
                detail.push_str(&format!("\nBlocked · {}", block_text(block)));
            }
            if let Some(plan) = game.offensive_plan(lane.plan) {
                let label =
                    if lane.held_back && lane.phase == ech_sim::OffensiveExecutionPhase::Planned {
                        "Held as Army reserve"
                    } else if lane.phase == ech_sim::OffensiveExecutionPhase::Active
                        && lane.block.is_none()
                        && lane.lifecycle == OffensiveLifecycle::Executing
                    {
                        "Orders active"
                    } else {
                        crate::offensive::plan_phase(game, plan)
                    };
                detail.push_str(&format!("\n{label} · {} admitted", lane.participants));
                lane_evidence(game, plan, &mut detail);
            }
        } else if army.child_objectives.contains_key(&corps) {
            detail.push_str("\nAssigned objective unavailable. Inspect the Corps orders.");
        }
        if let Some(defence) = game.defensive_operation(child) {
            detail.push_str(&format!("\n{}", priority(defence)));
        }
        sheet.responsibilities.push(Row {
            name: unit_inspector::formation_label(game, Some(corps)),
            detail,
            focus: topology.filter(|_| current).map(|topology| Focus {
                target: Target::Corps(corps),
                source,
                generation: topology.generation,
                delegation: Some(army.revision),
            }),
            inspect: Some(CorpsLink { source, corps }),
            mission: None,
            assigned_mission: None,
        });
    }
    if let Some(s) = game.operational_summary(army.army) {
        sheet.row(
            "Coverage",
            format!(
                "{} windows · {} gaps\n{} critical · {} thin",
                s.frontage, s.coverage_gaps, s.critical_gaps, s.thin
            ),
        );
    }
}

fn lane_evidence(game: &GameState, plan: &ech_sim::OffensivePlan, detail: &mut String) {
    use ech_sim::{
        MovementBlockReason as Block, MovementPlanSource, OffensiveDecisionReason as Decision,
        OffensiveParticipantStatus, OrderStatus,
    };
    use std::fmt::Write as _;

    let mut routes = 0;
    let mut blocked = 0;
    let mut moving = 0;
    let mut engaged = 0;
    let mut capacity = 0;
    let mut no_approach = 0;
    let mut first_capacity = None;
    for participant in &plan.execution.participants {
        if participant.status == OffensiveParticipantStatus::Removed
            || !game
                .unit(participant.unit_id)
                .is_some_and(ech_sim::Unit::is_on_map)
        {
            continue;
        }
        engaged += usize::from(game.engagement_for_unit(participant.unit_id).is_some());
        no_approach += usize::from(matches!(
            participant.decision.reason,
            Decision::NoLegalTarget
                | Decision::NoLegalApproach
                | Decision::OutsideLocalResponsibility
        ));
        if let Some(order) = game.order(participant.unit_id).filter(|order| {
            order.status().is_active()
                && order.source() == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
        }) {
            routes += 1;
            blocked += usize::from(order.status() == OrderStatus::Blocked);
            moving += usize::from(
                order.status() == OrderStatus::Moving
                    && participant.status == OffensiveParticipantStatus::Advancing,
            );
            if let Some(Block::OccupiedEdge { coordinate, .. }) = order.block_reason() {
                capacity += 1;
                first_capacity.get_or_insert(coordinate);
            }
        }
    }
    if plan.execution.phase == ech_sim::OffensiveExecutionPhase::Active || engaged > 0 {
        let _ = write!(detail, "\n{moving} moving · {engaged} engaged");
    }
    if routes > 0 || no_approach > 0 {
        let _ = write!(detail, "\nRoutes {routes} · {blocked} blocked");
        if no_approach > 0 {
            let _ = write!(detail, " · {no_approach} without a legal approach");
        }
        if let Some(cell) = first_capacity {
            let _ = write!(
                detail,
                "\nCapacity blocks {capacity} · first at ({}, {})",
                cell.q(),
                cell.r()
            );
        }
    }
    if let Some(cell) = plan.execution.failed_contacts.first() {
        let _ = write!(
            detail,
            "\nFailed contacts {} · first at ({}, {})",
            plan.execution.failed_contacts.len(),
            cell.q(),
            cell.r()
        );
    }
}

fn block_text(block: OffensivePlanBlockReason) -> String {
    use OffensivePlanBlockReason as Block;
    match block {
        Block::OwnerUnavailable(_) => "Current formation cannot command this frontage",
        Block::SourceMissing => "Frontline order missing",
        Block::SourceOwnershipChanged => "Frontline ownership changed",
        Block::SourcePendingProjection => "Frontage update pending",
        Block::SourceUnresolved(reason) => return crate::frontline::unresolved_reason_text(reason),
    }
    .into()
}
