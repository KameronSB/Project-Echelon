//! Dossier map links. A link can only accent its original committed generation.
use super::*;
use ech_sim::{
    ArmyFrontageStatus, DefensiveOperation, DefensiveThreatKind, EffectiveFrontLineResult,
    FrontComponentId, FrontLineOrderId, FrontageRole, GameState, OperationalProgress,
    ProgressReason,
};

const SECONDARIES: usize = 2;
pub(super) const FOCUS_LIMIT: usize = SECONDARIES + 5;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Target {
    Component(FrontComponentId),
    Corps(FormationId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Focus {
    pub(super) target: Target,
    source: FrontLineOrderId,
    generation: u64,
    delegation: Option<u64>,
}

impl Focus {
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
            && !front.components.is_empty()
            && self.delegation == army.map(|a| a.revision)
            && match self.target {
                Target::Component(id) => front.component(id).is_some(),
                Target::Corps(id) => army.is_some_and(|a| a.children.contains_key(&id)),
            }
    }
}

#[derive(Component, Default)]
pub(in crate::operational_ui) struct FocusButton(pub(super) Option<Focus>);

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
    match p.reason {
        R::Completed if p.held < p.objectives => "Ground lost since completion",
        R::Completed => "Complete",
        R::Planned => "Awaiting orders",
        R::Paused => "On hold",
        R::Combat | R::Advancing if p.lanes.iter().any(|l| l.block.is_some()) => "Partial",
        R::Combat | R::Advancing => "Continuing",
        R::Recovering | R::Supply | R::Waiting | R::StrongerDefence => "Watch",
        R::Protected | R::NoEligibleAttackers | R::Stalled => "Review",
        R::NoParticipants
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

pub(super) fn describe(sheet: &mut Sheet, game: &GameState, source: FrontLineOrderId) {
    let Some(topology) = game.committed_frontage_topology(source) else {
        sheet.row(
            "Responsibility",
            "Update pending. Previous geometry is historical.",
        );
        return;
    };
    if let Some(reason) = topology.unresolved {
        sheet.row("Blocked", crate::frontline::unresolved_reason_text(reason));
        return;
    }
    if let Some(EffectiveFrontLineResult::Unresolved { reason, .. }) =
        game.committed_effective_front_line_result(source)
    {
        sheet.row("Blocked", crate::frontline::unresolved_reason_text(*reason));
        return;
    }
    let army = game.army_delegation(source);
    let focus = |target| Focus {
        source,
        generation: topology.generation,
        delegation: army.map(|d| d.revision),
        target,
    };
    let mut rows = Vec::new();
    let links = game
        .front_line_order(source)
        .and_then(|line| game.oob().formation(line.commanding_formation()))
        .is_some_and(|record| {
            matches!(
                record.kind(),
                FormationKind::Army | FormationKind::ArmyCorps
            )
        });
    let scopes = game.frontage_responsibilities(source);
    for scope in &scopes {
        let title = component_name(scope.kind);
        if scope.kind == FrontageRole::Primary {
            rows.push(format!("{title} · {} edges\n{}", scope.edges, scope.reason));
            continue;
        }
        let label = format!("{title} · {} edges", scope.edges);
        if links && sheet.focus.len() < SECONDARIES {
            sheet.focus.push((
                focus(Target::Component(scope.component)),
                format!("{label}\n{}", scope.reason),
            ));
        }
        if rows.len() < 6 {
            rows.push(format!(
                "{label} · {} assigned\n{}",
                scope.assigned, scope.reason
            ));
        }
    }
    if rows.len() < scopes.len() {
        rows.push(format!(
            "{} more · select the line and use [ or ]",
            scopes.len() - rows.len()
        ));
    }
    if !rows.is_empty() {
        sheet.row("Responsibility", rows.join("\n"));
    }
    if army.is_none() {
        if game.offensive_plan_for_source(source).is_some()
            && let Some(record) = game.defensive_operation(source)
        {
            sheet.row("Defence", defence(record));
        }
        return;
    }
    if let Some(audit) = game.army_frontage_audit(source)
        && matches!(
            audit.status,
            ArmyFrontageStatus::Complete | ArmyFrontageStatus::Fallback
        )
    {
        for sector in audit.sectors.iter().filter(|s| !s.edges.is_empty()).take(5) {
            let label = unit_inspector::formation_label(game, Some(sector.corps));
            let duty = game
                .offensive_plan_for_source(sector.source)
                .and_then(|plan| game.operational_progress(plan.id))
                .map_or_else(
                    || {
                        game.defensive_operation(sector.source)
                            .map_or_else(|| "Assigned".to_owned(), priority)
                    },
                    |p| {
                        format!(
                            "{}  ·  {} / {} held",
                            p.reason.label(),
                            p.held,
                            p.objectives
                        )
                    },
                );
            sheet.focus.push((
                focus(Target::Corps(sector.corps)),
                format!("{label} · {} edges\n{duty}", sector.edges.len()),
            ));
        }
    }
}
