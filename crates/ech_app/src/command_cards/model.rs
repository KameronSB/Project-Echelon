//! Disposable projection of the controlled country's current operational tree.
use std::collections::{BTreeMap, BTreeSet};

use ech_sim::{CountryId, FormationId, FormationKind, GameState, UnitId, UnitRole};

use crate::combat::CombatVisibilityPolicy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Structure {
    country: Option<CountryId>,
    visibility: CombatVisibilityPolicy,
    oob: u64,
    membership: u64,
}

impl Structure {
    pub(super) fn current(
        sim: &crate::simulation::SimulationResource,
        visibility: CombatVisibilityPolicy,
    ) -> Self {
        Self {
            country: sim.strategic_country(),
            visibility,
            oob: sim.state().oob_structure_revision(),
            membership: sim.state().operational_membership_revision(),
        }
    }

    pub(super) fn admits(self, state: &GameState, id: FormationId) -> bool {
        self.country.is_some()
            && state.oob().formation(id).is_some_and(|record| {
                record.is_active()
                    && self.visibility.permits(record.faction())
                    && state.command_formation_country(id) == self.country
            })
    }
}

#[derive(Default)]
pub(super) struct Branch {
    pub(super) parent: Option<FormationId>,
    pub(super) children: Vec<FormationId>,
    pub(super) high: bool,
    /// Physical leaves, including reserves and excluding HQs. Presence is
    /// checked only for visible cards, so casualties need no tree rebuild.
    battalions: BTreeSet<UnitId>,
}

#[derive(Default)]
pub(super) struct Tree {
    pub(super) roots: Vec<FormationId>,
    /// Independent manoeuvre commands are first-class shelf sources.
    pub(super) independent: Vec<FormationId>,
    pub(super) attached_armies: Vec<FormationId>,
    pub(super) attached_corps: Vec<FormationId>,
    pub(super) battalion_hosts: Vec<FormationId>,
    pub(super) branches: BTreeMap<FormationId, Branch>,
}

impl Tree {
    pub(super) fn high_parent(&self, id: FormationId) -> Option<FormationId> {
        self.branches
            .get(&id)?
            .parent
            .filter(|parent| self.branches.get(parent).is_some_and(|b| b.high))
    }

    pub(super) fn expandable(&self, id: FormationId) -> bool {
        self.branches.get(&id).is_some_and(|branch| {
            branch.high
                && branch
                    .children
                    .iter()
                    .any(|child| self.branches.get(child).is_some_and(|b| b.high))
        })
    }

    /// Build only the visible high-command sequence. Bring the active
    /// ancestors to the front, retaining display order between siblings.
    pub(super) fn shelf(
        &self,
        focus: Option<FormationId>,
        expansion: &BTreeMap<FormationId, bool>,
        level: &mut Vec<FormationId>,
    ) -> usize {
        let mut path = focus.map(|id| self.path(id)).unwrap_or_default();
        path.retain(|id| self.branches.get(id).is_some_and(|b| b.high));
        let mut pending = Vec::new();
        let push = |stack: &mut Vec<_>, siblings: &[FormationId], first: Option<&FormationId>| {
            stack.extend(
                siblings
                    .iter()
                    .rev()
                    .filter(|&id| Some(id) != first)
                    .copied(),
            );
            if let Some(id) = first.filter(|id| siblings.contains(id)) {
                stack.push(*id);
            }
        };
        push(&mut pending, &self.roots, path.first());
        let mut depth = 0;
        while let Some(id) = pending.pop() {
            let Some(branch) = self.branches.get(&id).filter(|b| b.high) else {
                continue;
            };
            let preferred = if path.get(depth) == Some(&id) {
                depth += 1;
                path.get(depth)
            } else {
                None
            };
            level.push(id);
            if expansion.get(&id) == Some(&true) {
                push(&mut pending, &branch.children, preferred);
            }
        }
        depth
    }

    pub(super) fn build(state: &GameState, filter: Structure) -> Self {
        let oob = state.oob();
        let mut tree = Self::default();
        let mut ordered = oob
            .formations()
            .filter(|f| filter.admits(state, f.id()))
            .collect::<Vec<_>>();
        ordered.sort_by_key(|f| (f.display_slot(), f.id()));
        for record in &ordered {
            tree.branches.insert(
                record.id(),
                Branch {
                    high: matches!(
                        record.kind(),
                        FormationKind::Force
                            | FormationKind::ArmyGroup
                            | FormationKind::Army
                            | FormationKind::ArmyCorps
                    ),
                    ..Branch::default()
                },
            );
        }
        for record in &ordered {
            let id = record.id();
            if matches!(
                record.kind(),
                FormationKind::ArmyCorps | FormationKind::Regiment | FormationKind::AdHocGroup
            ) {
                tree.battalion_hosts.push(id);
            }
            if let Some(parent) = oob.effective_parent(id, state.clock().elapsed())
                && let Some(branch) = tree.branches.get_mut(&parent.id())
            {
                branch.children.push(id);
                if record.kind() == FormationKind::ArmyCorps {
                    tree.attached_corps.push(id);
                } else if record.kind() == FormationKind::Army {
                    tree.attached_armies.push(id);
                }
                if let Some(child) = tree.branches.get_mut(&id) {
                    child.parent = Some(parent.id());
                }
            } else if matches!(
                record.kind(),
                FormationKind::ArmyGroup
                    | FormationKind::Army
                    | FormationKind::ArmyCorps
                    | FormationKind::Force
            ) {
                tree.roots.push(id);
            } else if crate::operational_ui::formation_is_corps_subordinate_candidate(record)
                && oob.effective_parent(id, state.clock().elapsed()).is_none()
            {
                tree.independent.push(id);
            }
        }
        // Show the largest hosts first. Regiments and temporary hosts remain
        // available as compact entries when a physical battalion is selected.
        tree.battalion_hosts
            .sort_by_key(|id| !tree.branches.get(id).is_some_and(|branch| branch.high));
        // The validated graph is a forest. Each unit has one leaf and a
        // unique effective path, even when its organic parent differs.
        for record in ordered {
            let Some(unit) = record.unit().filter(|id| {
                state
                    .unit(*id)
                    .is_some_and(|u| u.role() == UnitRole::Battalion)
            }) else {
                continue;
            };
            let mut next = Some(record.id());
            while let Some(branch) = next.and_then(|id| tree.branches.get_mut(&id)) {
                branch.battalions.insert(unit);
                next = branch.parent;
            }
        }
        tree
    }

    pub(super) fn path(&self, selected: FormationId) -> Vec<FormationId> {
        let mut path = Vec::new();
        let mut next = Some(selected);
        while let Some(id) = next {
            let Some(branch) = self.branches.get(&id) else {
                break;
            };
            path.push(id);
            next = branch.parent;
        }
        path.reverse();
        path
    }
}

pub(super) fn short_name(state: &GameState, id: FormationId) -> String {
    state.oob().formation(id).map_or_else(
        || "Unavailable".into(),
        |record| {
            record
                .technical_label()
                .replace("Infantry Division", "Inf Div")
                .replace("Independent", "Ind")
                .replace("Army Corps", "Corps")
                .replace("Regiment", "Regt")
                .replace("Battalion", "Bn")
        },
    )
}

/// Retain the distinguishing ordinal/ID when a long label is abbreviated.
pub(super) fn fit(label: &str, chars: usize) -> String {
    let n = label.chars().count();
    if n <= chars {
        return label.to_owned();
    }
    let prefix: String = label.chars().take(chars.saturating_sub(6)).collect();
    let suffix: String = label.chars().skip(n.saturating_sub(3)).collect();
    format!("{prefix}...{suffix}")
}

/// Changes to another command's operations, appointment or staffing do not
/// invalidate a visible card. Membership is tracked separately by Structure.
#[derive(PartialEq)]
pub(super) struct Facts {
    commander: Option<ech_sim::OfficerId>,
    personnel: Option<ech_sim::PersonnelSummary>,
    supply: u64,
    hq_off_map: bool,
    status: &'static str,
    pub(super) policy: &'static str,
    pub(super) ratio: Option<crate::strength::Ratio>,
}

impl Facts {
    pub(super) fn read(state: &GameState, id: FormationId) -> Self {
        Self {
            commander: state.commander_for_formation(id).map(|o| o.id),
            personnel: state.formation_personnel_summary(id),
            supply: state.supply_revision(),
            hq_off_map: state
                .oob()
                .formation(id)
                .and_then(|f| f.hq_unit())
                .is_some_and(|hq| state.unit(hq).is_none_or(|u| !u.is_on_map())),
            status: operation_status(state, id),
            policy: crate::military::policy(state, id),
            ratio: crate::strength::Ratio::read(state, id),
        }
    }
}

impl Branch {
    pub(super) fn affected(&self, changes: &crate::simulation::PresentationInvalidations) -> bool {
        !self.battalions.is_disjoint(changes.changed_units())
    }

    pub(super) fn present(&self, state: &GameState) -> Vec<UnitId> {
        self.battalions
            .iter()
            .copied()
            .filter(|id| state.unit(*id).is_some_and(|u| u.is_on_map()))
            .collect()
    }

    pub(super) fn title(&self, state: &GameState, id: FormationId) -> String {
        let name = short_name(state, id);
        if self.parent.is_none()
            && state
                .oob()
                .formation(id)
                .is_some_and(|r| r.kind() == FormationKind::ArmyCorps)
        {
            format!("Ind.  {}", fit(&name, 15))
        } else {
            fit(&name, 20)
        }
    }

    pub(super) fn view(&self, state: &GameState, id: FormationId, facts: &Facts) -> CardView {
        let members = self.present(state);
        let leader = state.commander_for_formation(id).map_or_else(
            || {
                if state.named_commanders_enabled() {
                    "Commander vacant".into()
                } else {
                    "Unnamed command".into()
                }
            },
            |officer| format!("{} {}", short_rank(officer.rank), officer.name),
        );
        let condition = crate::personnel_ui::formation_summary(state, id, &members);
        let status = if facts.hq_off_map {
            "HQ off map"
        } else {
            facts.status
        };
        CardView {
            commander: fit(&leader, 22),
            count: if self.high {
                format!("{} sub  ·  {} Bn", self.children.len(), members.len())
            } else {
                let relationship = match self.parent {
                    None => "Independent",
                    Some(parent)
                        if state
                            .oob()
                            .formation(id)
                            .is_some_and(|r| r.administrative_parent() == Some(parent)) =>
                    {
                        "Organic"
                    }
                    Some(_)
                        if state
                            .battle_groups()
                            .any(|g| g.loans.iter().any(|loan| loan.formation == id)) =>
                    {
                        "Loaned"
                    }
                    Some(_) => "Attached",
                };
                format!("{} Bn  ·  {relationship}", members.len())
            },
            status,
            condition,
        }
    }
}

fn short_rank(rank: ech_sim::OfficerRank) -> &'static str {
    use ech_sim::OfficerRank::*;
    match rank {
        Captain => "Capt",
        Major => "Maj",
        LieutenantColonel => "Lt Col",
        Colonel => "Col",
        Brigadier => "Brig",
        BrigadierGeneral => "Brig Gen",
        MajorGeneral => "Maj Gen",
        LieutenantGeneral => "Lt Gen",
        General => "Gen",
        FieldMarshal => "FM",
    }
}

pub(super) struct CardView {
    pub(super) commander: String,
    pub(super) count: String,
    pub(super) status: &'static str,
    pub(super) condition: crate::personnel_ui::CommandCondition,
}

/// Shared short status for the shelf, OOB and command tray. Inspect only the
/// linked plan headers and the existing display clock. Participant and route
/// details belong in Operations.
fn offensive_status(state: &GameState, plan: &ech_sim::OffensivePlan) -> &'static str {
    use ech_sim::{OffensiveExecutionPhase as Phase, OffensiveLifecycle as Lifecycle};
    let interruption = |lane: &ech_sim::OffensivePlan| match lane.execution.phase {
        Phase::Completed => Some("Complete"),
        Phase::Planned => Some("Planned"),
        Phase::Paused if lane.execution.suspended.is_some() => Some("Blocked"),
        Phase::Paused => Some("Paused"),
        Phase::Active if state.committed_frontage_topology(lane.source).is_none() => {
            Some("Updating")
        }
        Phase::Active if lane.execution.suspended.is_some() => Some("Blocked"),
        Phase::Active
            if matches!(
                lane.execution.reorganisation.lifecycle,
                Lifecycle::Culminated | Lifecycle::Reorganising
            ) =>
        {
            Some("Recovering")
        }
        Phase::Active if state.offensive_recovery_recent(lane.id) => Some("Recovering"),
        Phase::Active => None,
    };
    if let Some(status) = interruption(plan) {
        return status;
    }
    let Some(army) = state.army_delegation(plan.source) else {
        return if state.offensive_lane_quiet(plan.id) {
            "Stalled"
        } else {
            "Offensive"
        };
    };
    let lanes = state.execution_plans(plan);
    let mut interrupted = (lanes.len() < army.child_objectives.len()).then_some("Blocked");
    let mut active = 0usize;
    let mut quiet = 0;
    for lane in lanes {
        if matches!(lane.execution.phase, Phase::Completed | Phase::Planned) {
            continue;
        }
        if let Some(reason) = interruption(lane) {
            interrupted = Some(reason);
        } else {
            active += 1;
            quiet += usize::from(state.offensive_lane_quiet(lane.id));
        }
    }
    match (active > 0, interrupted) {
        (true, Some(_)) => "Partial",
        (_, Some(status)) => status,
        (true, None) if active == quiet => "Stalled",
        (true, None) => "Offensive",
        (false, None) => "Waiting",
    }
}

/// Use indexed, committed orders. A parent Army delegates execution, so its
/// frontage does not imply an independently executing Army participant list.
pub(crate) fn operation_status(state: &GameState, id: FormationId) -> &'static str {
    if state
        .handoff_for(id)
        .is_some_and(|r| matches!(r.status, ech_sim::HandoffStatus::Waiting(_)))
    {
        return "Handoff pending";
    }
    if let Some(mission) = state.frontage_mission_for_owner(id) {
        use ech_sim::{FrontageMissionKind as Kind, FrontageMissionStatus as Status};
        match (mission.status, mission.request.kind) {
            (Status::Suspended, _) => return "Mission paused",
            (Status::Active, Kind::Contain) => return "Containment",
            (Status::Active, Kind::Reduce) => return "Reducing",
            (Status::Active, Kind::HoldSecondary) => return "Secondary front",
            _ => {}
        }
    }
    let march = state.formation_relocation(id);
    if let Some(plan) = march.filter(|plan| {
        plan.participants
            .iter()
            .any(|participant| state.relocation_owner(participant.unit_id) == Some(plan.id))
    }) {
        match plan.status {
            ech_sim::RelocationStatus::Moving => return "Marching",
            ech_sim::RelocationStatus::Stalled => return "March blocked",
            ech_sim::RelocationStatus::Completed => return "In place",
            ech_sim::RelocationStatus::PartialCompletion => return "Partly in place",
            ech_sim::RelocationStatus::Cancelled => {}
        }
    }
    if let Some(front) = state.front_line_order_for_formation(id) {
        let source = front.id();
        if state
            .fallback_for_source(source)
            .is_some_and(|plan| plan.phase.holds_responsibility())
        {
            return "Fallback";
        }
        if let Some(point) = state.objective_for_source(source) {
            match point.phase {
                ech_sim::FrontLineObjectivePhase::Capturing => return "Capture",
                ech_sim::FrontLineObjectivePhase::Holding => return "Hold",
                ech_sim::FrontLineObjectivePhase::Cleared => {}
            }
        }
        if let Some(plan) = state.offensive_plan_for_source(source) {
            return offensive_status(state, plan);
        }
        if let Some(army) = state.army_delegation(source) {
            return if army.fallback.is_empty() {
                "Delegated"
            } else {
                "Fallback"
            };
        }
        if state.defensive_operation(source).is_some() {
            return "Defence";
        }
        return "Frontline";
    }
    if state.reserve_formation(id).is_some() {
        return "Reserve";
    }
    // Reporting to a command with a line is insufficient. The branch must
    // actually be on the parent's retained frontline roster.
    if let Some(parent) = state.oob().effective_parent(id, state.clock().elapsed())
        && let Some(line) = state.front_line_order_for_formation(parent.id())
        && line.participating_formations().contains(&id)
    {
        return match parent.kind() {
            FormationKind::ArmyCorps => "On Corps front",
            FormationKind::Division => "On Division front",
            _ => "On parent front",
        };
    }
    if march.is_some_and(|plan| plan.status == ech_sim::RelocationStatus::Cancelled) {
        return "Cancelled";
    }
    "No front"
}
