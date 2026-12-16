//! Client-local objective drawing, inspection and disposable planning geometry.
use crate::session::SessionAppExt;
use std::collections::BTreeMap;

use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};
use ech_core::MicroHexCoord;
use ech_sim::{
    CommandResult, FrontLineOrderId, GameCommand, GameState, OffensivePlan,
    OffensivePlanCommandResult, OffensivePlanId, OffensivePlanPreview, OffensivePlanStatus,
    validate_offensive_objective,
};

use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    toolbar::{ActiveMapTool, ToolbarContext, ToolbarState},
};

#[path = "offensive_roles.rs"]
mod roles;
pub(crate) use roles::RoleFilter;

/// An active Army order can still have every Corps suspended.
pub(crate) fn plan_phase(state: &GameState, plan: &OffensivePlan) -> &'static str {
    if plan.execution.phase == ech_sim::OffensiveExecutionPhase::Active
        && state.army_delegation(plan.source).is_some()
    {
        "Army order active"
    } else {
        crate::toolbar::phase_label(plan)
    }
}

/// Keep the command room, the dossier and the active tool on the same
/// retained roster. A frontage assignment alone does not start an attack.
pub(crate) fn progress_evidence(
    plan: &OffensivePlan,
    progress: &ech_sim::OperationalProgress,
) -> String {
    let mut text = String::new();
    if progress.delegated > 0 {
        text.push_str(&format!(
            "{} / {} Corps orders active\n",
            progress.active_lanes, progress.delegated
        ));
    }
    if plan.execution.phase == ech_sim::OffensiveExecutionPhase::Planned
        && progress.participants == 0
    {
        text.push_str(&format!(
            "{} Bn on the frontline roster  ·  {} assigned",
            progress.authorised, progress.assigned
        ));
    } else {
        text.push_str(&format!(
            "{} Bn admitted  ·  {} ready  ·  {} manual\n{} moving  ·  {} engaged  ·  {} blocked\n{} holding  ·  {} recovering  ·  {} on roster\nReserve   {} designated  ·  {} waiting  ·  {} exploiting",
            progress.participants, progress.ready, progress.manual,
            progress.moving, progress.engaged, progress.blocked,
            progress.holding, progress.recovering, progress.authorised,
            progress.reserves, progress.waiting, progress.committed,
        ));
    }
    use ech_sim::ProgressReason as Reason;
    let detail = match progress.reason {
        Reason::StrongerDefence => format!("{} held by defence estimates", progress.stronger),
        Reason::Supply => format!(
            "{} low supply  ·  stock {} / {}  ·  {} disconnected",
            progress.low_supply, progress.stock, progress.capacity, progress.unconnected
        ),
        Reason::Recovering => format!("{} recovering", progress.recovering),
        Reason::Protected => format!("{} protected duties", progress.protected),
        Reason::SplitFront => format!("Secondary fronts   {}", progress.secondary.len()),
        Reason::Topology if progress.pending > 0 => {
            format!("{} pending projections", progress.pending)
        }
        Reason::Topology => "Check the affected Corps in Operations.".into(),
        Reason::FailedContacts => format!("{} failed contacts", progress.failed_contacts),
        Reason::ExploitationLimit => format!("{} reached the depth limit", progress.depth_limited),
        Reason::UnsupportedObjective | Reason::Waiting => format!(
            "{} routes  ·  {} without an approach  ·  {} capacity blocks",
            progress.routes, progress.no_approach, progress.capacity_blocks
        ),
        Reason::Stalled => format!(
            "{} ticks without progress  ·  {} observations",
            progress.quiet_ticks, progress.observations
        ),
        _ => return text,
    };
    text.push('\n');
    text.push_str(&detail);
    text
}

/// Developer detail for one execution lane. Distances are geometric and
/// deliveries are the last observed supply result, never a prediction.
fn progress_detail(p: &ech_sim::OperationalProgress) -> String {
    let distance = p
        .distance
        .map_or_else(|| "unknown".into(), |n| n.to_string());
    format!(
        "Front generation {:?}  ·  primary {:?}\nSecondary {:?}\nFront roster {}  ·  assigned {}\nNearest unheld target   {distance} hexes\nRoutes {}  ·  queued waypoints {}\nCapacity blocks {}  ·  no approach {}\nStock {} / {}  ·  disconnected {}  ·  pending {}\nBreaches {}  ·  depth limited {}\nQuiet for {} ticks over {} samples",
        p.generation,
        p.primary,
        p.secondary,
        p.authorised,
        p.assigned,
        p.routes,
        p.queued,
        p.capacity_blocks,
        p.no_approach,
        p.stock,
        p.capacity,
        p.unconnected,
        p.access_pending,
        p.breaches,
        p.depth_limited,
        p.quiet_ticks,
        p.observations,
    )
}

pub(crate) fn progress_text(
    state: &GameState,
    plan: &OffensivePlan,
    progress: &ech_sim::OperationalProgress,
) -> String {
    use ech_sim::ProgressReason as R;
    let headline = match progress.reason {
        _ if progress.moving == 0
            && progress.engaged == 0
            && state.offensive_recovery_recent(plan.id) =>
        {
            "Recovering"
        }
        R::Advancing | R::Combat
            if progress.active_lanes < progress.delegated || progress.blocked > 0 =>
        {
            "Partial progress"
        }
        R::Stalled => "Stalled · No recent progress",
        R::FailedContacts if progress.engaged == 0 && progress.moving == 0 => {
            "Stalled · Failed contacts"
        }
        reason => reason.label(),
    };
    format!(
        "{}\n{}\n{}",
        headline,
        progress_evidence(plan, progress),
        progress_guidance(state, plan, progress),
    )
}

/// A deferred Corps may have a valid objective but still be held back.
/// Point the player to its Army before suggesting an execution action.
pub(crate) fn progress_guidance(
    state: &GameState,
    plan: &OffensivePlan,
    progress: &ech_sim::OperationalProgress,
) -> &'static str {
    use ech_sim::OffensiveExecutionPhase as Phase;
    if progress.reason == ech_sim::ProgressReason::Stalled && progress.capacity_blocks > 0 {
        return if progress.failed_contacts > 0 {
            "Free stacking space. Open Operations and review failed contacts before reactivating."
        } else {
            "Check the blocked hex and free stacking space on the approach."
        };
    }
    if progress.reason == ech_sim::ProgressReason::SplitFront {
        return if plan.execution.phase == Phase::Active {
            "Corps suspended. Pause the Army plan. Check the primary sectors in Operations."
        } else {
            "Corps suspended. Restore valid primary sectors before resuming."
        };
    }
    if plan.execution.phase == Phase::Planned
        && let Some(reserve) = state.reserve_formation(plan.owner)
        && reserve.committed.len() < reserve.participants.len()
        && let Some(source) = state.front_line_order_for_formation(reserve.owner)
        && let Some(army) = state.army_delegation(source.id())
        && army.child_objectives.contains_key(&plan.owner)
        && let Some(parent) = army.offensive.and_then(|id| state.offensive_plan(id))
    {
        return match parent.execution.phase {
            Phase::Active => "Army reserve. Use Commit at Army level to release this Corps.",
            Phase::Paused => "Army reserve. Review the paused Army plan before committing.",
            Phase::Planned => "Army reserve. Use Execute on the Army plan to begin the offensive.",
            Phase::Completed => "Army reserve. The Army objective is complete.",
        };
    }
    progress.reason.guidance()
}

#[cfg(test)]
pub(crate) fn install_toolbar_test(app: &mut App) {
    app.init_resource::<PreviewCache>().add_systems(
        PreUpdate,
        maintain_objectives.after(crate::clock::apply_queued_commands),
    );
}

pub(crate) struct OffensivePresentationPlugin;
impl Plugin for OffensivePresentationPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<OffensiveTool>()
            .init_session_resource::<PreviewCache>()
            .init_session_resource::<ObjectiveLayers>()
            .init_session_resource::<roles::RoleBadges>()
            .add_session_systems(
                Update,
                maintain_objectives
                    .before(crate::clock::GameplayCommandCollection::Toolbar)
                    .before(crate::hud::HudApplied)
                    .after(crate::clock::AuthoritativeTick),
            )
            .add_session_systems(
                Update,
                objective_keyboard.in_set(crate::clock::GameplayCommandCollection::FrontLine),
            )
            .add_session_systems(
                PostUpdate,
                objective_pointer
                    .after(crate::selection::MapHoverResolved)
                    .after(crate::defensive::DefensivePointerResolved)
                    .after(crate::frontline_objective::ObjectivePointerResolved)
                    .before(crate::selection::FrontLineAssignmentResolved),
            )
            .add_session_systems(
                PostUpdate,
                (render_objectives, roles::render_role_badges)
                    .after(crate::selection::SelectionResolved),
            );
    }
}

#[derive(Default, Resource)]
pub(crate) struct OffensiveTool {
    pub(crate) roles: roles::ParticipantRoles,
    pub(crate) detail_page: usize,
    pub(crate) selected: Option<OffensivePlanId>,
    source: Option<FrontLineOrderId>,
    pub(crate) drawing: bool,
    stroke: bool,
    draft: Vec<MicroHexCoord>,
    error: Option<String>,
    awaiting: bool,
    pending_corps: Option<ech_sim::FormationId>,
    pending_execution: Option<ech_sim::OffensiveExecutionAction>,
    pub(crate) revision: u64,
    pub(crate) inspector: String,
}

impl OffensiveTool {
    pub(crate) const fn source(&self) -> Option<FrontLineOrderId> {
        self.source
    }
    /// Exercise the exact objective sampling and validation path in input probes.
    #[cfg(any(test, debug_assertions))]
    pub(crate) fn stage_offensive_stroke(&mut self, state: &GameState, cells: &[MicroHexCoord]) {
        if self.drawing {
            for (index, cell) in cells.iter().enumerate() {
                self.sample(state, Some(*cell), index == 0);
            }
            self.stroke = false;
            self.revision = self.revision.saturating_add(1);
        }
    }
    pub(crate) fn draft_size(&self) -> usize {
        self.draft.len()
    }
    pub(crate) fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }
    pub(crate) const fn draft_active(&self) -> bool {
        self.drawing || self.awaiting
    }
    pub(crate) fn open(&mut self, state: &GameState, source: FrontLineOrderId) -> bool {
        let Some(line) = state.front_line_order(source) else {
            return false;
        };
        if state.offensive_plan_for_source(source).is_none()
            && state
                .offensive_source_eligibility(source, line.owning_faction())
                .is_err()
        {
            return false;
        }
        self.source = Some(source);
        self.selected = state.offensive_plan_for_source(source).map(|p| p.id);
        self.drawing = self.selected.is_none();
        self.draft.clear();
        self.error = None;
        self.stroke = false;
        self.awaiting = false;
        self.pending_corps = None;
        self.revision = self.revision.saturating_add(1);
        true
    }
    pub(crate) fn begin_edit(&mut self, state: &GameState) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            if !state.corps_can_receive_objective(plan.owner)
                && matches!(
                    plan.execution.phase,
                    ech_sim::OffensiveExecutionPhase::Active
                        | ech_sim::OffensiveExecutionPhase::Paused
                )
            {
                return;
            }
            self.source = Some(plan.source);
            self.draft = plan.objective_cells.clone();
            self.drawing = true;
            self.stroke = false;
            self.error = None;
            self.revision = self.revision.saturating_add(1);
        }
    }
    pub(crate) fn can_confirm(&self) -> bool {
        self.drawing
            && !self.stroke
            && !self.awaiting
            && self.draft.len() >= 2
            && self.error.is_none()
    }
    fn sample(&mut self, state: &GameState, cell: Option<MicroHexCoord>, start: bool) {
        if start {
            self.draft.clear();
            self.error = None;
            self.stroke = true;
        }
        let Some(cell) = cell else {
            self.error = Some("Finish the stroke inside the loaded map.".to_owned());
            self.revision = self.revision.saturating_add(1);
            return;
        };
        if self.draft.last() == Some(&cell) && self.error.is_none() {
            return;
        }
        if let Some(index) = self.draft.iter().position(|previous| *previous == cell) {
            self.draft.truncate(index + 1);
        } else if let Some(&last) = self.draft.last() {
            self.draft = ech_core::loop_erased_path(
                self.draft.iter().copied().chain(last.line_to(cell).skip(1)),
            );
        } else {
            self.draft.push(cell);
        }
        self.error = validate_offensive_objective(state.map(), &self.draft)
            .err()
            .map(|e| e.to_string());
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn confirm(&mut self, state: &GameState, queue: &mut CommandQueue) {
        if !self.can_confirm() {
            return;
        }
        let Some(line) = self.source.and_then(|id| state.front_line_order(id)) else {
            return;
        };
        self.pending_corps = None;
        queue.push(if let Some(plan_id) = self.selected {
            if state.corps_can_receive_objective(line.commanding_formation()) {
                self.pending_corps = Some(line.commanding_formation());
                GameCommand::SetCorpsObjective {
                    issuing_faction: line.owning_faction(),
                    corps: line.commanding_formation(),
                    objective_cells: self.draft.clone(),
                }
            } else {
                GameCommand::EditOffensivePlan {
                    issuing_faction: line.owning_faction(),
                    plan_id,
                    objective_cells: self.draft.clone(),
                }
            }
        } else {
            GameCommand::CreateOffensivePlan {
                issuing_faction: line.owning_faction(),
                source: line.id(),
                objective_cells: self.draft.clone(),
            }
        });
        self.awaiting = true;
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn set_posture(
        &mut self,
        state: &GameState,
        queue: &mut CommandQueue,
        posture: ech_sim::OffensivePosture,
    ) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            queue.push(GameCommand::SetOffensivePosture {
                issuing_faction: plan.faction,
                plan_id: plan.id,
                posture,
            });
            self.error = None;
        }
    }
    pub(crate) fn set_reserve_policy(
        &mut self,
        state: &GameState,
        queue: &mut CommandQueue,
        policy: ech_sim::OffensiveReservePolicy,
    ) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            queue.push(GameCommand::SetOffensiveReservePolicy {
                issuing_faction: plan.faction,
                plan_id: plan.id,
                policy,
            });
            self.error = None;
        }
    }

    pub(crate) fn set_enemy_handling(
        &mut self,
        state: &GameState,
        queue: &mut CommandQueue,
        policy: ech_sim::OffensiveEnemyHandling,
    ) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            queue.push(GameCommand::SetOffensiveEnemyHandling {
                issuing_faction: plan.faction,
                plan_id: plan.id,
                policy,
            });
            self.error = None;
        }
    }

    pub(crate) fn set_exploitation_policy(
        &mut self,
        state: &GameState,
        queue: &mut CommandQueue,
        policy: ech_sim::OffensiveExploitationPolicy,
    ) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            queue.push(GameCommand::SetOffensiveExploitationPolicy {
                issuing_faction: plan.faction,
                plan_id: plan.id,
                policy,
            });
            self.error = None;
        }
    }

    pub(crate) fn execution_action(
        &mut self,
        state: &GameState,
        queue: &mut CommandQueue,
        action: ech_sim::OffensiveExecutionAction,
    ) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            queue.push(GameCommand::SetOffensiveExecution {
                issuing_faction: plan.faction,
                plan_id: plan.id,
                action,
            });
            self.pending_execution = Some(action);
            self.error = None;
        }
    }
    pub(crate) fn delete(&mut self, state: &GameState, queue: &mut CommandQueue) {
        if let Some(plan) = self.selected.and_then(|id| state.offensive_plan(id)) {
            queue.push(GameCommand::DeleteOffensivePlan {
                issuing_faction: plan.faction,
                plan_id: plan.id,
            });
        }
    }
    pub(crate) fn cancel_drawing(&mut self) {
        self.drawing = false;
        self.stroke = false;
        self.awaiting = false;
        self.pending_corps = None;
        self.draft.clear();
        self.error = None;
        self.revision = self.revision.saturating_add(1);
    }
    pub(crate) fn close(&mut self) {
        self.roles.clear();
        self.detail_page = 0;
        self.pending_execution = None;
        self.cancel_drawing();
        self.selected = None;
        self.source = None;
        self.inspector.clear();
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct PreviewStamp {
    plan: u64,
    projection: Option<u64>,
    generation: Option<u64>,
    status: Option<OffensivePlanStatus>,
    participation: u64,
    oob: u64,
    membership: u64,
    strength: u64,
}
struct CachedPreview {
    stamp: PreviewStamp,
    plan: OffensivePlan,
    preview: OffensivePlanPreview,
    inspector: String,
    details: Vec<String>,
    diagnostics_current: bool,
}
#[derive(Default, Resource)]
struct PreviewCache {
    plans: BTreeMap<OffensivePlanId, CachedPreview>,
    revision: u64,
}

impl PreviewCache {
    fn refresh(&mut self, state: &GameState) {
        self.refresh_geometry(state);
        self.refresh_diagnostics(state, None);
    }

    // Geometry remains current independently of whether the developer drawer is open.
    fn refresh_geometry(&mut self, state: &GameState) {
        let before = self.plans.len();
        self.plans
            .retain(|id, _| state.offensive_plan(*id).is_some());
        if before != self.plans.len() {
            self.revision = self.revision.saturating_add(1);
        }
        for plan in state.offensive_plans() {
            let stamp = PreviewStamp {
                plan: plan.revision,
                projection: state.front_line_projection_revision(plan.source),
                generation: state.front_line_effective_generation(plan.source),
                status: state.offensive_plan_status(plan.id),
                participation: state
                    .front_line_order(plan.source)
                    .map_or(0, |l| l.participation_revision()),
                oob: state.oob_structure_revision(),
                membership: state.operational_membership_revision(),
                strength: state.manoeuvre_roster_revision(),
            };
            if self.plans.get(&plan.id).is_some_and(|p| p.stamp == stamp) {
                continue;
            }
            let Some(preview) = state.offensive_plan_preview(plan.id) else {
                continue;
            };
            self.plans.insert(
                plan.id,
                CachedPreview {
                    stamp,
                    plan: plan.clone(),
                    preview,
                    inspector: String::new(),
                    details: Vec::new(),
                    diagnostics_current: false,
                },
            );
            self.revision = self.revision.saturating_add(1);
        }
    }

    // Only formats retained decisions; this never invokes a planner or solver.
    fn refresh_diagnostics(&mut self, state: &GameState, selected: Option<OffensivePlanId>) {
        for cached in self.plans.values_mut().filter(|cached| {
            !cached.diagnostics_current && selected.is_none_or(|id| cached.plan.id == id)
        }) {
            let plan = &cached.plan;
            let preview = &cached.preview;
            let owner = state
                .oob()
                .formation(plan.owner)
                .map_or("Unavailable formation", |f| f.technical_label());
            let status = match preview.status {
                OffensivePlanStatus::Ready => {
                    "Valid authored objective; feasibility untested".to_owned()
                }
                OffensivePlanStatus::Blocked(reason) => {
                    format!("BLOCKED: {}", block_reason_text(reason))
                }
            };
            let lifecycle = match plan.execution.phase {
                ech_sim::OffensiveExecutionPhase::Planned => "PLANNED",
                ech_sim::OffensiveExecutionPhase::Active => {
                    match plan.execution.reorganisation.lifecycle {
                        ech_sim::OffensiveLifecycle::Executing => "EXECUTING",
                        ech_sim::OffensiveLifecycle::Culminated => "CULMINATED",
                        ech_sim::OffensiveLifecycle::Reorganising => "REORGANISING",
                        ech_sim::OffensiveLifecycle::Ready => "READY",
                    }
                }
                ech_sim::OffensiveExecutionPhase::Paused => "PAUSED",
                ech_sim::OffensiveExecutionPhase::Completed => "COMPLETED",
            };
            let mut suspension = plan.execution.suspended.map_or(String::new(), |reason| {
                format!("\nSUSPENDED: {}", block_reason_text(reason))
            });
            if let Some(reason) = plan.execution.reorganisation.reason {
                suspension.push_str(match reason {
                    ech_sim::CulminationReason::InsufficientReadyPower => {
                        "\nRecovering: insufficient ready combat power"
                    }
                    ech_sim::CulminationReason::FailedContactRequiresReactivation => {
                        "\nFailed contact: explicit reactivation required"
                    }
                    ech_sim::CulminationReason::FrontageSafety => {
                        "\nHolding gains while Critical frontage is repaired"
                    }
                });
            }
            let Some(progress) = state.operational_progress(plan.id) else {
                continue;
            };
            let assessment = progress_text(state, plan, &progress);
            // An Army has no local tasks, reserves or deployment of its
            // own. Show the effective Corps reports, including overrides.
            if state.army_delegation(plan.source).is_some() {
                cached.inspector = format!(
                    "ARMY OFFENSIVE #{} | {}{suspension}\n{owner} | source {}\n{assessment}\nObjectives held {} / {}\nHold {} / Attack {} / Support {}\nReserve cohort {} · committed {}\nFailed contacts {}\n{status}\nOpen Details for each Corps report.",
                    plan.id,
                    plan_phase(state, plan),
                    plan.source,
                    progress.held,
                    progress.objectives,
                    progress.holding,
                    progress.attack,
                    progress.support,
                    progress.reserves,
                    progress.committed,
                    progress.failed_contacts,
                );
                cached.details = state
                    .execution_plans(plan)
                    .into_iter()
                    .filter_map(|lane| {
                        let evidence = state.operational_progress(lane.id)?;
                        let name = state.oob().formation(lane.owner)?.technical_label();
                        Some(format!(
                            "{name} | plan {} | source {}\n{}\n{}",
                            lane.id,
                            lane.source,
                            progress_text(state, lane, &evidence),
                            progress_detail(&evidence)
                        ))
                    })
                    .collect();
                cached.diagnostics_current = true;
                continue;
            }
            let waiting = progress.waiting;
            let committed = progress.committed;
            let local_tasks = state.offensive_enemy_handling_summary(plan.id);
            let task_summary = local_tasks.map_or_else(String::new, |summary| {
                format!(
                    "Enemy Handling: {}\nLocal tasks: {} contain / {} reduce\nMain objective participants: {}",
                    enemy_handling_label(plan.enemy_handling),
                    summary.containment_tasks,
                    summary.reduction_tasks,
                    summary.main_participants,
                )
            });
            let safety = &plan.execution.safety;
            let safety_text = format!(
                "Frontage Hold {} | Critical deficit {} (power {}){}",
                safety.holds.len(),
                safety.critical_deficit,
                safety.missing_power,
                if safety.critical_deficit > 0 {
                    "\nOffensive constrained by frontage safety"
                } else {
                    ""
                }
            );
            let inspector = format!(
                "OFFENSIVE #{id} | {lifecycle}{suspension}\n{owner} [{owner_id}] | source {source}\nMain objective: {objective_cells} fixed cells\n{task_summary}\n{safety_text}\nPosture: {posture} | Revision {revision}\nParticipants: {participants} | H/A/S {hold}/{attack}/{support}\nReserve policy: {reserve} | target {target}\nReserve cohort: {cohort} | waiting {waiting}\nCommitted/exploiting: {committed}\nExploitation: {exploitation}\nFailed contacts: {failed} | Manual: {manual}\n{status}\nDetails: Hold reasons, breaches and reserves",
                id = plan.id,
                owner_id = plan.owner,
                source = plan.source,
                objective_cells = plan.objective_cells.len(),
                posture = match plan.execution.posture {
                    ech_sim::OffensivePosture::Cautious => "Cautious",
                    ech_sim::OffensivePosture::Balanced => "Balanced",
                    ech_sim::OffensivePosture::Aggressive => "Aggressive",
                },
                revision = plan.execution.planner_revision,
                participants = progress.participants,
                hold = progress.holding,
                attack = progress.attack,
                support = progress.support,
                reserve = reserve_policy_label(plan.execution.reserve_policy),
                cohort = progress.reserves,
                target = plan.execution.reserves.target,
                exploitation = exploitation_policy_label(plan.execution.exploitation_policy),
                failed = progress.failed_contacts,
                manual = progress.manual,
            );
            let mut details = operational_detail_pages(&plan.execution);
            details.push(format!("{assessment}\n{}", progress_detail(&progress)));
            details.push(format!("OPERATIONAL RESERVE\nReserve waiting: {waiting}\nReserve committed/exploiting: {committed}{}", breakthrough_counts_text(&plan.execution)));
            for task in plan.execution.local_tasks.active.values() {
                let ids = task
                    .participants
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                details.push(format!(
                    "LOCAL TASK #{} | {}\nSeparated enemy: {} cells\nContainment power: {} / {} required\nParticipants: {}\nUnitIds: {}\nMain objective: {} fixed cells retained",
                    task.id.0,
                    match task.kind {
                        ech_sim::OffensiveLocalTaskKind::Contain => "Contain",
                        ech_sim::OffensiveLocalTaskKind::Reduce => "Reduce",
                    },
                    task.cells.len(),
                    task.assigned_containment_power,
                    task.required_containment_power,
                    task.participants.len(),
                    if ids.is_empty() { "none" } else { &ids },
                    plan.objective_cells.len(),
                ));
            }
            cached.inspector = inspector;
            cached.details = details;
            cached.diagnostics_current = true;
        }
    }
}

pub(crate) const fn enemy_handling_label(policy: ech_sim::OffensiveEnemyHandling) -> &'static str {
    match policy {
        ech_sim::OffensiveEnemyHandling::ObjectivePriority => "Objective Priority",
        ech_sim::OffensiveEnemyHandling::Balanced => "Balanced",
        ech_sim::OffensiveEnemyHandling::ReductionPriority => "Reduction Priority",
    }
}

pub(crate) const fn reserve_policy_label(policy: ech_sim::OffensiveReservePolicy) -> &'static str {
    use ech_sim::OffensiveReservePolicy as Policy;
    match policy {
        Policy::None => "None",
        Policy::Auto => "Auto",
        Policy::Percent10 => "10%",
        Policy::Percent20 => "20%",
        Policy::Percent30 => "30%",
    }
}

pub(crate) const fn exploitation_policy_label(
    policy: ech_sim::OffensiveExploitationPolicy,
) -> &'static str {
    match policy {
        ech_sim::OffensiveExploitationPolicy::None => "None",
        ech_sim::OffensiveExploitationPolicy::Limited => "Limited",
    }
}

/// Format only retained operational decisions; inspecting a plan never searches for breaches.
pub(crate) fn breakthrough_summary_text(execution: &ech_sim::OffensiveExecution) -> String {
    use ech_sim::{OffensiveBreachPhase as Phase, OffensiveExploitationState as Commitment};
    let state = &execution.breakthroughs;
    let candidates = state
        .breaches
        .iter()
        .filter(|breach| breach.phase == Phase::Candidate)
        .count();
    let secured = state
        .breaches
        .iter()
        .filter(|breach| matches!(breach.phase, Phase::Secured | Phase::Exploitable))
        .count();
    let active = state
        .commitments
        .values()
        .filter(|commitment| {
            matches!(
                commitment.state,
                Commitment::Committed | Commitment::Exploiting
            )
        })
        .count();
    let mut output = format!(
        "\nBreaches: {candidates} candidate | {secured} secured\nExploitation active: {active}"
    );
    let commitment = state
        .commitments
        .iter()
        .find(|(_, commitment)| {
            matches!(
                commitment.state,
                Commitment::Committed | Commitment::Exploiting
            )
        })
        .or_else(|| state.commitments.iter().next());
    let breach = commitment
        .and_then(|(_, commitment)| {
            state
                .breaches
                .iter()
                .find(|breach| breach.id == commitment.breach_id)
        })
        .or_else(|| state.breaches.first());
    if let Some(breach) = breach {
        output.push_str(&format!(
            "\nBreach #{}: {} ({})\nShoulders {} | support {}",
            breach.id.value(),
            breach_phase_label(breach.phase),
            breach_reason_label(breach.reason),
            breach.shoulders,
            breach.support
        ));
    }
    if let Some((unit, commitment)) = commitment {
        let label = match commitment.state {
            Commitment::Committed => "Committed",
            Commitment::Exploiting => "Exploiting",
            Commitment::Halted => "Halted",
            Commitment::Released => "Released",
        };
        output.push_str(&format!(
            "\nReserve {unit}: {label} | depth {}/{}",
            commitment.depth, commitment.maximum_depth
        ));
        if let Some(reason) = commitment.halt_reason {
            output.push_str(&format!(
                "\nHalt: {}",
                exploitation_halt_reason_label(reason)
            ));
        }
    }
    output
}

fn breakthrough_counts_text(execution: &ech_sim::OffensiveExecution) -> String {
    let candidates = execution
        .breakthroughs
        .breaches
        .iter()
        .filter(|b| b.phase == ech_sim::OffensiveBreachPhase::Candidate)
        .count();
    let secured = execution
        .breakthroughs
        .breaches
        .iter()
        .filter(|b| {
            matches!(
                b.phase,
                ech_sim::OffensiveBreachPhase::Secured | ech_sim::OffensiveBreachPhase::Exploitable
            )
        })
        .count();
    let active = execution
        .breakthroughs
        .commitments
        .values()
        .filter(|c| {
            matches!(
                c.state,
                ech_sim::OffensiveExploitationState::Committed
                    | ech_sim::OffensiveExploitationState::Exploiting
            )
        })
        .count();
    format!("\nBreaches: {candidates} candidate | {secured} secured\nExploitation active: {active}")
}

fn commitment_reason_label(reason: ech_sim::OffensiveCommitmentReason) -> &'static str {
    use ech_sim::OffensiveCommitmentReason as Reason;
    match reason {
        Reason::NotEvaluated => "not yet evaluated",
        Reason::ExploitationDisabled => "exploitation disabled",
        Reason::BreachNotSecured => "breach not secured",
        Reason::PerBreachLimit => "per-breach commitment limit",
        Reason::NoEligibleReserve => "no eligible nearby reserve in this responsibility",
        Reason::NoFriendlyApproach => "no friendly approach in the pinned envelope",
        Reason::Committed => "reserve committed",
    }
}

/// Cached pages keep every retained breach/commitment inspectable within the panel.
fn operational_detail_pages(execution: &ech_sim::OffensiveExecution) -> Vec<String> {
    let mut pages = vec![format!(
        "LOCAL COORDINATION{}\n\nFailed contacts: {}\nExplicit Pause/Resume permits retry.",
        holding_diagnostic_text(execution),
        execution.failed_contacts.len()
    )];
    for breach in &execution.breakthroughs.breaches {
        let observation = breach.commitment_observation;
        let committed = execution
            .breakthroughs
            .commitments
            .iter()
            .filter(|(_, c)| c.breach_id == breach.id)
            .map(|(id, _)| id.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        pages.push(format!("BREACH #{} | {}\nFormation {} | captor {}\nCaptured ({}, {})\nSecurity: {}\nShoulders {} | support {}\nReserve available at evaluation: {}\nLast commitment pass:\nEligible {} | attempted {}\n{}\nCommitted UnitIds: {}", breach.id.value(), breach_phase_label(breach.phase), breach.responsibility, breach.unit_id, breach.captured.q(), breach.captured.r(), breach_reason_label(breach.reason), breach.shoulders, breach.support, match breach.observed_reserve_available() { Some(true) => "yes", Some(false) => "no", None => "not evaluated" }, observation.eligible_reserves, observation.attempted_reserves, commitment_reason_label(observation.reason), if committed.is_empty() { "none" } else { &committed }));
    }
    for (unit, commitment) in &execution.breakthroughs.commitments {
        let participant = execution.participants.iter().find(|p| p.unit_id == *unit);
        pages.push(format!("RESERVE UNIT {unit}\nResponsibility: {}\nBreach #{} | {:?}\nDepth: {} / {}\nHalt: {}\nParticipant status: {}\nLast local decision: {}\n\nDepth and breach remain pinned.\nManual orders retain priority.", participant.map_or("removed".to_owned(), |p| p.responsibility.to_string()), commitment.breach_id.value(), commitment.state, commitment.depth, commitment.maximum_depth, commitment.halt_reason.map_or("none", exploitation_halt_reason_label), participant.map_or("removed", |p| participant_status_label(p.status)), participant.map_or("participant removed", |p| participant_decision_label(p.decision.reason))));
    }
    pages
}

fn participant_status_label(status: ech_sim::OffensiveParticipantStatus) -> &'static str {
    use ech_sim::OffensiveParticipantStatus as Status;
    match status {
        Status::Waiting => "Waiting",
        Status::Advancing => "Advancing",
        Status::ManualOverride => "Manual orders",
        Status::Stalled => "Stalled",
        Status::Failed => "Failed contact",
        Status::Removed => "Removed",
        Status::Satisfied => "Objective satisfied",
    }
}

fn participant_decision_label(reason: ech_sim::OffensiveDecisionReason) -> &'static str {
    use ech_sim::OffensiveDecisionReason as Reason;
    match reason {
        Reason::AwaitingRevision => "awaiting local opportunity",
        Reason::Favourable => "favourable local step",
        Reason::FrontageHold => "overall commitment ceiling reached",
        Reason::InsufficientEstimatedStrength => "estimated strength below posture threshold",
        Reason::InsufficientOrganisation => "insufficient Organisation",
        Reason::NoLegalTarget => "no legal local target",
        Reason::NoLegalApproach => "no legal route or attack",
        Reason::ManualOverride => "manual orders have priority",
        Reason::AlreadyEngaged => "already engaged",
        Reason::ExposedAdvance => "unsafe exposure",
        Reason::OutsideLocalResponsibility => "outside fixed responsibility",
        Reason::SourceUnresolved => "source unresolved",
        Reason::FailedContact => "failed contact; Pause/Resume required",
        Reason::ObjectiveSatisfied => "objective reached",
        Reason::Removed => "participant removed",
        Reason::FrontageSafety => "offensive constrained by frontage safety",
        Reason::RejoiningObjective => "rejoining main objective lane",
        Reason::OperationalReserve => "withheld operational reserve",
    }
}

const fn breach_phase_label(phase: ech_sim::OffensiveBreachPhase) -> &'static str {
    use ech_sim::OffensiveBreachPhase as Phase;
    match phase {
        Phase::LocalSuccess => "Local success",
        Phase::Candidate => "Candidate",
        Phase::Secured => "Secured",
        Phase::Exploitable => "Exploitable",
    }
}

const fn breach_reason_label(reason: ech_sim::OffensiveBreachReason) -> &'static str {
    use ech_sim::OffensiveBreachReason as Reason;
    match reason {
        Reason::OrdinaryCapture => "ordinary capture",
        Reason::Disconnected => "disconnected",
        Reason::InsufficientOrganisation => "low Organisation",
        Reason::UnsecuredShoulders => "unsafe shoulders",
        Reason::NoContinuation => "no continuation",
        Reason::FailedContact => "failed contact",
        Reason::NoReserve => "no available reserve",
        Reason::Ready => "ready",
    }
}

const fn exploitation_halt_reason_label(
    reason: ech_sim::OffensiveExploitationHaltReason,
) -> &'static str {
    use ech_sim::OffensiveExploitationHaltReason as Reason;
    match reason {
        Reason::FrontageSafety => "reassigned to minimum frontage safety",
        Reason::Paused => "plan paused",
        Reason::Cancelled => "execution cancelled",
        Reason::Completed => "execution completed",
        Reason::PolicyDisabled => "exploitation disabled",
        Reason::SourceUnresolved => "source frontline unresolved",
        Reason::ManualOverride => "manual orders have priority",
        Reason::MembershipRemoved => "participant removed",
        Reason::InsufficientOrganisation => "insufficient Organisation",
        Reason::FailedContact => "failed contact; explicit reactivation required",
        Reason::UnsafeShoulders => "unsafe shoulders",
        Reason::Disconnected => "friendly connection lost",
        Reason::ExcessiveOpposition => "opposition too strong",
        Reason::NoLegalApproach => "no legal approach",
        Reason::DepthLimit => "local depth limit reached",
        Reason::ObjectiveReached => "objective reached",
    }
}

/// Read-only explanation of retained decisions; never runs the planner.
fn holding_diagnostic_text(execution: &ech_sim::OffensiveExecution) -> String {
    use ech_sim::{OffensiveDecisionReason as Reason, OffensiveLocalRole as Role};
    if execution.phase != ech_sim::OffensiveExecutionPhase::Active {
        return String::new();
    }
    let priority = [
        Reason::FailedContact,
        Reason::InsufficientEstimatedStrength,
        Reason::InsufficientOrganisation,
        Reason::ExposedAdvance,
        Reason::FrontageHold,
        Reason::NoLegalApproach,
        Reason::NoLegalTarget,
        Reason::OutsideLocalResponsibility,
        Reason::AlreadyEngaged,
        Reason::ManualOverride,
        Reason::SourceUnresolved,
        Reason::AwaitingRevision,
    ];
    let mut reasons = priority
        .into_iter()
        .enumerate()
        .filter_map(|(priority, reason)| {
            let count = execution
                .participants
                .iter()
                .filter(|p| p.decision.role == Role::Hold && p.decision.reason == reason)
                .count();
            (count > 0).then_some((count, priority, reason))
        })
        .collect::<Vec<_>>();
    reasons.sort_by_key(|(count, priority, _)| (std::cmp::Reverse(*count), *priority));
    let mut lines = Vec::new();
    for (count, _, reason) in reasons.into_iter().take(2) {
        let description = match reason {
            Reason::FailedContact => "failed contact; Pause/Resume required".to_owned(),
            Reason::InsufficientEstimatedStrength => {
                let best = execution
                    .participants
                    .iter()
                    .filter(|p| p.decision.role == Role::Hold && p.decision.reason == reason)
                    .max_by_key(|p| {
                        u64::from(p.decision.friendly.attack_power) * 100
                            / u64::from(p.decision.enemy.defence_power.max(1))
                    });
                best.map_or_else(
                    || "estimated power below posture threshold".to_owned(),
                    |p| {
                        let ratio = u64::from(p.decision.friendly.attack_power) * 100
                            / u64::from(p.decision.enemy.defence_power.max(1));
                        format!(
                            "estimate {ratio}% < {}% required",
                            p.decision.required_ratio_percent
                        )
                    },
                )
            }
            Reason::InsufficientOrganisation => format!(
                "Organisation rejected; current minimum {}%",
                execution.posture.rules().minimum_organisation_percent
            ),
            Reason::ExposedAdvance => "cohesion/exposure rejected".to_owned(),
            Reason::FrontageHold => "commitment ceiling reached".to_owned(),
            Reason::NoLegalApproach => "no legal attack or route".to_owned(),
            Reason::NoLegalTarget => "no legal local target".to_owned(),
            Reason::OutsideLocalResponsibility => {
                "outside fixed frontage responsibility".to_owned()
            }
            Reason::AlreadyEngaged => "already engaged".to_owned(),
            Reason::ManualOverride => "manual orders have priority".to_owned(),
            Reason::SourceUnresolved => "source frontline unresolved".to_owned(),
            _ => "awaiting local planning revision".to_owned(),
        };
        lines.push(format!("{count}: {description}"));
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("\nLast Hold reasons:\n{}", lines.join("\n"))
    }
}

pub(crate) fn block_reason_text(reason: ech_sim::OffensivePlanBlockReason) -> String {
    use ech_sim::OffensivePlanBlockReason;
    match reason {
        OffensivePlanBlockReason::SourceUnresolved(reason) => format!(
            "Source unresolved: {}",
            crate::frontline::unresolved_reason_text(reason)
        ),
        OffensivePlanBlockReason::SourcePendingProjection => {
            "Source awaiting simulation reconciliation.".to_owned()
        }
        OffensivePlanBlockReason::SourceMissing => "Source frontline no longer exists.".to_owned(),
        OffensivePlanBlockReason::SourceOwnershipChanged => {
            "Source no longer belongs to this plan's owner.".to_owned()
        }
        OffensivePlanBlockReason::OwnerUnavailable(reason) => {
            ech_sim::OffensivePlanRejection::OwnerUnavailable(reason).to_string()
        }
    }
}

fn maintain_objectives(
    hud: Option<Res<crate::hud::HudLayout>>,
    simulation: Res<SimulationResource>,
    outcome: Res<CommandOutcome>,
    mut tool: ResMut<OffensiveTool>,
    mut cache: ResMut<PreviewCache>,
    mut toolbar: ResMut<ToolbarState>,
    mut map_tool: ResMut<ActiveMapTool>,
) {
    let state = simulation.state();
    if let Some(action) = tool.pending_execution.take() {
        use ech_sim::{OffensiveExecutionAction as Action, OffensiveExecutionPhase as Phase};
        let accepted = tool
            .selected
            .and_then(|id| state.offensive_plan(id))
            .is_some_and(|plan| {
                matches!(
                    (action, plan.execution.phase),
                    (
                        Action::Execute | Action::Resume,
                        Phase::Active | Phase::Completed
                    ) | (Action::Pause, Phase::Paused)
                        | (Action::Cancel, Phase::Planned)
                )
            });
        if !accepted {
            tool.error = Some(match outcome.result.as_ref() {
                Some(CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
                    reason,
                ))) => reason.to_string(),
                _ => "Execution did not activate. Check the source and participant status."
                    .to_owned(),
            });
        }
    }
    if tool.awaiting {
        // The previous frame's queue has been drained. Match authoritative
        // identity and payload, rather than whichever producer last wrote UI feedback.
        let pending_corps = tool.pending_corps.take();
        let accepted = tool
            .source
            .and_then(|source| state.offensive_plan_for_source(source))
            .filter(|plan| {
                // An explicit Corps override gets a new ID. Verify both ends of
                // the delegation instead of accepting any fresh plan here.
                let matches_identity = if let Some(corps) = pending_corps {
                    state
                        .oob()
                        .effective_parent(corps, state.clock().elapsed())
                        .and_then(|parent| state.front_line_order_for_formation(parent.id()))
                        .and_then(|line| state.army_delegation(line.id()))
                        .is_some_and(|d| {
                            d.child_objectives.get(&corps).copied() == tool.selected
                                && d.overrides.get(&corps) == Some(&plan.id)
                        })
                } else {
                    tool.selected.is_none_or(|id| id == plan.id)
                };
                matches_identity && plan.objective_cells == tool.draft
            });
        if let Some(plan) = accepted {
            tool.selected = Some(plan.id);
            tool.cancel_drawing();
            *map_tool = ActiveMapTool::None;
        } else {
            tool.awaiting = false;
            tool.error = Some(match outcome.result.as_ref() {
                Some(CommandResult::OffensivePlan(OffensivePlanCommandResult::Rejected(
                    reason,
                ))) => reason.to_string(),
                Some(CommandResult::HierarchyRejected(
                    ech_sim::CommandHierarchyRejection::InsufficientScope,
                )) if pending_corps.is_some() => {
                    "Keep the Corps objective close to its assigned lane.".to_owned()
                }
                Some(CommandResult::HierarchyRejected(
                    ech_sim::CommandHierarchyRejection::InsufficientScope,
                )) => "Draw at least two connected objective cells per Corps.".to_owned(),
                _ => "The objective was not accepted. Redraw or cancel and try again.".to_owned(),
            });
            *map_tool = if tool.selected.is_some() {
                ActiveMapTool::OffensiveEdit
            } else {
                ActiveMapTool::OffensiveDraw
            };
            tool.revision = tool.revision.saturating_add(1);
        }
    }
    if tool
        .source
        .is_some_and(|s| state.front_line_order(s).is_none())
        || tool
            .selected
            .is_some_and(|id| state.offensive_plan(id).is_none())
    {
        tool.close();
        if toolbar.context() == ToolbarContext::OffensivePlan {
            toolbar.activate(ToolbarContext::FormationSelection);
            *map_tool = ActiveMapTool::None;
        }
    }
    if toolbar.context() != ToolbarContext::OffensivePlan
        && !tool.awaiting
        && (tool.selected.is_some() || tool.drawing)
    {
        tool.close();
    }
    let revision = cache.revision;
    let diagnostics = hud
        .as_deref()
        .is_none_or(|hud| hud.visible(crate::hud::HudPanel::OwnershipDiagnostics));
    if simulation.is_changed() {
        // Changes to a delegated Corps, queued movement, supply or a
        // progress observation do not require new objective geometry.
        for cached in cache.plans.values_mut() {
            cached.diagnostics_current = false;
        }
    }
    if hud.is_none() {
        cache.refresh(state);
    } else {
        cache.refresh_geometry(state);
        if diagnostics && let Some(selected) = tool.selected {
            cache.refresh_diagnostics(state, Some(selected));
        }
    }
    if cache.revision != revision {
        // Normal player summaries are cached by tool revision, not raw diagnostic text.
        tool.revision = tool.revision.saturating_add(1);
    }
    let selected = tool.selected;
    tool.roles
        .refresh(state, selected.and_then(|id| state.offensive_plan(id)));
    let mut text = if tool.drawing {
        format!(
            "OFFENSIVE OBJECTIVE\nPLANNING ONLY\n\nSource frontline: {:?}\n{} fixed objective cells\n\n{}\n\nDrag a new stroke to replace.\nRetrace to erase the tail.\nRelease, then Confirm / Enter.\nEscape cancels.",
            tool.source,
            tool.draft.len(),
            tool.error
                .as_deref()
                .unwrap_or("Connected objective; feasibility untested")
        )
    } else if diagnostics {
        tool.selected
            .and_then(|id| cache.plans.get(&id))
            .map_or(String::new(), |p| {
                let page = tool.detail_page % (p.details.len() + 1);
                if page == 0 { p.inspector.clone() }
                else { format!("OFFENSIVE {} | Detail {}/{}\n{}\n\nDetails button: next / return to summary", p.plan.id, page, p.details.len(), p.details[page - 1]) }
            })
    } else {
        String::new()
    };
    if !tool.drawing
        && let Some(error) = &tool.error
    {
        text.push_str(&format!("\nCommand: {error}"));
    }
    if tool.inspector != text {
        tool.inspector = text;
        tool.revision = tool.revision.saturating_add(1);
    }
}

fn objective_keyboard(
    capture: Option<Res<crate::ui_theme::UiInputCapture>>,
    keyboard: Res<ButtonInput<KeyCode>>,
    simulation: Res<SimulationResource>,
    mut tool: ResMut<OffensiveTool>,
    mut queue: ResMut<CommandQueue>,
    mut toolbar: ResMut<ToolbarState>,
    mut map_tool: ResMut<ActiveMapTool>,
) {
    if capture
        .as_deref()
        .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
    {
        return;
    }
    if toolbar.context() != ToolbarContext::OffensivePlan {
        return;
    }
    if keyboard.just_pressed(KeyCode::Escape) {
        tool.cancel_drawing();
        *map_tool = ActiveMapTool::None;
        if tool.selected.is_none() {
            tool.close();
            toolbar.activate(ToolbarContext::FormationSelection);
        }
    } else if keyboard.just_pressed(KeyCode::Enter) {
        tool.confirm(simulation.state(), &mut queue);
    }
}

#[derive(SystemParam)]
struct PointerContext<'w> {
    hud: Option<Res<'w, crate::hud::HudLayout>>,
    ui_capture: Option<Res<'w, crate::ui_theme::UiInputCapture>>,
    relocation: Option<Res<'w, crate::relocation::RelocationUi>>,
    tool: ResMut<'w, OffensiveTool>,
    capture: ResMut<'w, crate::frontline::FrontLinePointerCapture>,
    toolbar: ResMut<'w, ToolbarState>,
    map_tool: ResMut<'w, ActiveMapTool>,
    selection: ResMut<'w, crate::selection::MapSelection>,
    formations: ResMut<'w, crate::operational_ui::FormationSelection>,
    frontline: ResMut<'w, crate::frontline::FrontLineToolState>,
    combat: ResMut<'w, crate::combat::CombatPanelState>,
}

#[allow(clippy::too_many_arguments)]
fn objective_pointer(
    mut commands: Commands,
    mouse: Res<ButtonInput<MouseButton>>,
    simulation: Res<SimulationResource>,
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    ui_scale: Res<UiScale>,
    panel: Res<crate::oob_panel::OobPanelState>,
    toolbar_capture: Res<crate::toolbar::ToolbarPointerCapture>,
    stack: Res<crate::selection::StackTrayState>,
    cards: Res<crate::command_cards::CorpsCommandCardPointerCapture>,
    combat_capture: Res<crate::combat::CombatPointerCapture>,
    cache: Res<PreviewCache>,
    mut context: PointerContext,
) {
    if context
        .relocation
        .as_deref()
        .is_some_and(crate::relocation::RelocationUi::blocks_map_orders)
        || *context.map_tool == ActiveMapTool::FallbackDraw
    {
        return;
    }
    if context.capture.blocks_map_pointer() && !context.tool.drawing {
        return;
    }
    if context.tool.drawing {
        context.capture.consume_objective_pointer();
    }
    let Ok(window) = windows.single() else {
        return;
    };
    let cursor = window.cursor_position();
    let ui = crate::ui_theme::UiScaleContext::from_window(window, ui_scale.0);
    let blocked = context
        .ui_capture
        .as_deref()
        .is_some_and(crate::ui_theme::UiInputCapture::blocks_map_pointer)
        || context.hud.as_deref().map_or_else(
            || crate::operational_ui::cursor_over_operational_ui(cursor, &panel, ui),
            |hud| hud.contains_pointer(cursor, ui),
        )
        || toolbar_capture.blocks_map_pointer()
        || stack.blocks_map_pointer(cursor, ui)
        || cards.blocks_map_pointer()
        || (!context.tool.drawing && combat_capture.blocks_map_pointer());
    if context.tool.drawing {
        if blocked {
            if mouse.just_released(MouseButton::Left) && context.tool.stroke {
                context.tool.sample(simulation.state(), None, false);
                context.tool.stroke = false;
            }
            return;
        }
        let start = mouse.just_pressed(MouseButton::Left);
        if start
            || (context.tool.stroke
                && (mouse.pressed(MouseButton::Left) || mouse.just_released(MouseButton::Left)))
        {
            let cell = context.selection.hovered();
            context.tool.sample(simulation.state(), cell, start);
        }
        if mouse.just_released(MouseButton::Left) {
            context.tool.stroke = false;
            context.tool.revision = context.tool.revision.saturating_add(1);
        }
        return;
    }
    if blocked || !mouse.just_pressed(MouseButton::Left) || context.frontline.blocks_map_orders() {
        return;
    }
    let (Some(cursor), Ok((camera, transform))) = (cursor, cameras.single()) else {
        return;
    };
    let hit = objective_at_cursor(
        &cache,
        simulation.state(),
        camera,
        transform,
        cursor,
        ui.ui_to_screen(Vec2::splat(10.0)).map_or(10.0, |v| v.x),
    );
    if let Some(id) = hit
        && let Some(plan) = simulation.state().offensive_plan(id)
    {
        // Existing blocked objectives remain selectable even if capability was lost.
        context.tool.close();
        context.tool.selected = Some(id);
        context.tool.source = Some(plan.source);
        context.formations.select(plan.owner);
        context.selection.clear_units();
        context.frontline.cancel();
        context.frontline.select_order(None);
        context.combat.close();
        context.toolbar.activate(ToolbarContext::OffensivePlan);
        if context.hud.is_some() && simulation.can_command_faction(plan.faction) {
            commands.queue(crate::toolbar::open_offensive);
        }
        *context.map_tool = ActiveMapTool::None;
        context.capture.consume_objective_pointer();
    }
}

pub(crate) fn world_cell(state: &GameState, cell: MicroHexCoord) -> Option<Vec3> {
    let p = crate::map_layout::micro_hex_center_xz(cell);
    Some(Vec3::new(
        p.x,
        crate::terrain::elevation_to_world_height(state.map().get(cell)?.elevation()) + 0.24,
        p.y,
    ))
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let d = b - a;
    let length = d.length_squared();
    if length == 0.0 {
        return p.distance(a);
    }
    p.distance(a + d * ((p - a).dot(d) / length).clamp(0.0, 1.0))
}

fn objective_at_cursor(
    cache: &PreviewCache,
    state: &GameState,
    camera: &Camera,
    transform: &GlobalTransform,
    cursor: Vec2,
    tolerance: f32,
) -> Option<OffensivePlanId> {
    cache
        .plans
        .iter()
        .flat_map(|(id, p)| {
            p.plan.objective_cells.windows(2).filter_map(move |pair| {
                let a = camera
                    .world_to_viewport(transform, world_cell(state, pair[0])?)
                    .ok()?;
                let b = camera
                    .world_to_viewport(transform, world_cell(state, pair[1])?)
                    .ok()?;
                let distance = segment_distance(cursor, a, b);
                (distance.is_finite() && distance <= tolerance).then_some((distance, *id))
            })
        })
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, id)| id)
}

#[derive(Default, Resource)]
struct ObjectiveLayers {
    layers: [ManagedMeshLayer; 4],
    materials: Vec<Handle<StandardMaterial>>,
    stamp: Option<(u64, u64, Option<OffensivePlanId>)>,
}

pub(crate) fn ribbon(data: &mut MeshData, a: Vec3, b: Vec3, width: f32) {
    let direction = Vec2::new(b.x - a.x, b.z - a.z).normalize_or_zero();
    if direction == Vec2::ZERO {
        return;
    }
    let side = Vec3::new(-direction.y, 0.0, direction.x) * width * 0.5;
    let Ok(index) = u32::try_from(data.positions.len()) else {
        return;
    };
    data.positions
        .extend([a - side, a + side, b + side, b - side].map(|v| v.to_array()));
    data.normals.extend([[0.0, 1.0, 0.0]; 4]);
    data.indices
        .extend([index, index + 1, index + 2, index, index + 2, index + 3]);
}
pub(crate) fn diamond(data: &mut MeshData, p: Vec3, radius: f32, crossed: bool) {
    let points = [
        p + Vec3::X * radius,
        p + Vec3::Z * radius,
        p - Vec3::X * radius,
        p - Vec3::Z * radius,
    ];
    for i in 0..4 {
        ribbon(data, points[i], points[(i + 1) % 4], 0.055);
    }
    if crossed {
        ribbon(data, points[0], points[2], 0.055);
        ribbon(data, points[1], points[3], 0.055);
    }
}

#[allow(clippy::too_many_arguments)]
fn render_objectives(
    mut commands: Commands,
    simulation: Res<SimulationResource>,
    cache: Res<PreviewCache>,
    tool: Res<OffensiveTool>,
    formations: Option<Res<crate::operational_ui::FormationSelection>>,
    mut layers: ResMut<ObjectiveLayers>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    // All fixed objectives stay selectable. Only one command supplies the
    // approach arrow, even when Army and Corps share an objective segment.
    let focused = tool.selected.or_else(|| {
        let state = simulation.state();
        let line = state.front_line_order_for_formation(formations.as_ref()?.selected()?)?;
        state.offensive_plan_for_source(line.id()).map(|p| p.id)
    });
    let stamp = (cache.revision, tool.revision, focused);
    if layers.stamp == Some(stamp) {
        return;
    }
    layers.stamp = Some(stamp);
    if layers.materials.is_empty() {
        for color in [
            Color::srgb(0.92, 0.4, 0.95),
            Color::srgb(1.0, 0.65, 0.15),
            Color::srgb(0.85, 0.85, 0.96),
            Color::srgb(0.2, 0.95, 0.95),
        ] {
            layers.materials.push(materials.add(StandardMaterial {
                base_color: color,
                unlit: true,
                ..default()
            }));
        }
    }
    let mut geometry: [MeshData; 4] = std::array::from_fn(|_| MeshData::default());
    for (id, p) in &cache.plans {
        let blocked = p.preview.status != OffensivePlanStatus::Ready;
        let layer = usize::from(blocked);
        let Some(points) = p
            .plan
            .objective_cells
            .iter()
            .map(|c| world_cell(simulation.state(), *c))
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        for pair in points.windows(2) {
            ribbon(
                &mut geometry[layer],
                pair[0],
                pair[1],
                if focused == Some(*id) { 0.16 } else { 0.07 },
            );
        }
        for p in points {
            diamond(&mut geometry[layer], p, 0.22, blocked);
        }
        if focused == Some(*id)
            && let Some((source, target)) = p.preview.direction
            && let (Some(a), Some(b)) = (
                world_cell(simulation.state(), source),
                world_cell(simulation.state(), target),
            )
        {
            // Constant bounded dash count; elevated to the map's known height bound.
            let height = simulation.map_bounds().map_or(a.y.max(b.y), |bounds| {
                crate::terrain::elevation_to_world_height(bounds.maximum_elevation) + 0.3
            });
            let a = Vec3::new(a.x, height, a.z);
            let b = Vec3::new(b.x, height, b.z);
            for i in 0..16 {
                ribbon(
                    &mut geometry[2],
                    a.lerp(b, i as f32 / 16.0),
                    a.lerp(b, (i as f32 + 0.5) / 16.0),
                    0.055,
                );
            }
            let back = (a - b).normalize_or_zero() * 0.65;
            let side = Vec3::new(-back.z, 0.0, back.x) * 0.5;
            ribbon(&mut geometry[2], b, b + back + side, 0.08);
            ribbon(&mut geometry[2], b, b + back - side, 0.08);
        }
    }
    if tool.drawing {
        let layer = if tool.error.is_some() { 1 } else { 3 };
        let points = tool
            .draft
            .iter()
            .filter_map(|c| world_cell(simulation.state(), *c))
            .collect::<Vec<_>>();
        for pair in points.windows(2) {
            ribbon(&mut geometry[layer], pair[0], pair[1], 0.13);
        }
        for p in points {
            diamond(&mut geometry[layer], p, 0.25, tool.error.is_some());
        }
    }
    for (i, data) in geometry.into_iter().enumerate() {
        match layers.layers[i].apply(GeneratedGeometry::from_mesh_data(data), &mut meshes) {
            ManagedMeshChange::Spawn(mesh) => {
                let entity = commands
                    .spawn((
                        Name::new("Offensive objective planning layer"),
                        Mesh3d(mesh),
                        bevy::light::NotShadowCaster,
                        MeshMaterial3d(layers.materials[i].clone()),
                        Transform::default(),
                        Visibility::Visible,
                    ))
                    .id();
                layers.layers[i].set_entity(entity);
            }
            ManagedMeshChange::Show(entity) => {
                commands.entity(entity).insert(Visibility::Visible);
            }
            ManagedMeshChange::Hide(entity) => {
                commands.entity(entity).insert(Visibility::Hidden);
            }
            ManagedMeshChange::None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::camera::{CameraProjection, ComputedCameraValues, RenderTargetInfo, ScalingMode};
    use ech_core::{SyntheticMapConfig, generate_synthetic_map};
    use ech_sim::{
        FactionId, FormationId, FrontLineCommandResult, TerritorialControl,
        build_provisional_scenario,
    };

    include!("offensive_authoring_tests.rs");
    include!("offensive_observability_tests.rs");

    fn fixture() -> (GameState, FrontLineOrderId) {
        let mut state = build_provisional_scenario(
            generate_synthetic_map(SyntheticMapConfig::demonstration()).unwrap(),
        )
        .unwrap();
        let edge = *state
            .territorial_boundary(FactionId::SideA)
            .edges()
            .first()
            .unwrap();
        let result = state.apply_command(&GameCommand::CreateFrontLineOrder {
            issuing_faction: FactionId::SideA,
            commanding_formation: FormationId::new(110),
            edges: vec![edge],
        });
        let CommandResult::FrontLineOrder(FrontLineCommandResult::Created { order_id, .. }) =
            result
        else {
            panic!("{result:?}");
        };
        (state, order_id)
    }
    fn install_plan(state: &mut GameState, source: FrontLineOrderId) -> OffensivePlanId {
        let result = state.apply_command(&GameCommand::CreateOffensivePlan {
            issuing_faction: FactionId::SideA,
            source,
            objective_cells: vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)],
        });
        let CommandResult::OffensivePlan(OffensivePlanCommandResult::Created(id)) = result else {
            panic!("{result:?}");
        };
        id
    }
    fn app_for(state: GameState) -> App {
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .init_resource::<CommandOutcome>()
            .init_resource::<CommandQueue>()
            .init_resource::<ToolbarState>()
            .init_resource::<ActiveMapTool>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<UiScale>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<crate::toolbar::ToolbarPointerCapture>()
            .init_resource::<crate::selection::StackTrayState>()
            .init_resource::<crate::selection::MapSelection>()
            .init_resource::<crate::command_cards::CorpsCommandCardPointerCapture>()
            .init_resource::<crate::combat::CombatPointerCapture>()
            .init_resource::<crate::combat::CombatPanelState>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<crate::frontline::FrontLinePointerCapture>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_plugins(OffensivePresentationPlugin);
        app
    }

    fn pointer_app(state: GameState, source: FrontLineOrderId, hud: bool) -> App {
        let mut tool = OffensiveTool::default();
        assert!(tool.open(&state, source));
        let mut app = App::new();
        app.insert_resource(SimulationResource::new(state))
            .insert_resource(tool)
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<UiScale>()
            .init_resource::<PreviewCache>()
            .init_resource::<CommandQueue>()
            .init_resource::<crate::oob_panel::OobPanelState>()
            .init_resource::<crate::toolbar::ToolbarPointerCapture>()
            .init_resource::<crate::selection::StackTrayState>()
            .init_resource::<crate::command_cards::CorpsCommandCardPointerCapture>()
            .init_resource::<crate::combat::CombatPointerCapture>()
            .init_resource::<crate::combat::CombatPanelState>()
            .init_resource::<crate::selection::MapSelection>()
            .init_resource::<crate::operational_ui::FormationSelection>()
            .init_resource::<crate::frontline::FrontLineToolState>()
            .init_resource::<crate::frontline::FrontLinePointerCapture>()
            .init_resource::<crate::ui_theme::UiInputCapture>()
            .insert_resource(ActiveMapTool::OffensiveDraw)
            .init_resource::<ToolbarState>()
            .add_systems(Update, objective_pointer);
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::OffensivePlan);
        app.world_mut()
            .resource_mut::<crate::selection::MapSelection>()
            .set_hovered(Some(MicroHexCoord::new(4, -2)));
        let mut window = Window::default();
        window.resolution.set(1920., 1080.);
        app.world_mut().spawn((window, PrimaryWindow));
        if hud {
            app.init_resource::<crate::hud::HudLayout>();
            crate::hud::refresh_layout(app.world_mut());
        }
        app
    }

    #[test]
    fn occupied_hex_offensive_draw_and_edit_sample_terrain_through_release() {
        for edit in [false, true] {
            let (mut state, source) = fixture();
            if edit {
                install_plan(&mut state, source);
            }
            let mut app = pointer_app(state.clone(), source, true);
            if edit {
                app.world_mut()
                    .resource_mut::<OffensiveTool>()
                    .begin_edit(&state);
                app.insert_resource(ActiveMapTool::OffensiveEdit);
            }
            let cells = crate::selection::drawing_tests::drag_over_counters(&mut app);
            let tool = app.world().resource::<OffensiveTool>();
            assert_eq!(tool.draft, cells);
            assert!(!tool.stroke);
            assert_eq!(tool.source, Some(source));
        }
    }

    #[test]
    fn hud_offensive_pointer_uses_published_bounds_and_preserves_legacy_fallback() {
        let (state, source) = fixture();
        let before = state.clone();
        for hud in [false, true] {
            let mut app = pointer_app(state.clone(), source, hud);
            if hud {
                app.world_mut()
                    .resource_mut::<crate::hud::HudLayout>()
                    .set_dock_width(320.);
                crate::hud::refresh_layout(app.world_mut());
            }
            let point = Vec2::new(360., 950.);
            let ui = crate::ui_theme::UiScaleContext::new(Vec2::new(1920., 1080.), 1.);
            assert!(crate::operational_ui::cursor_over_inspector(
                Some(point),
                ui
            ));
            if hud {
                assert!(
                    !app.world()
                        .resource::<crate::hud::HudLayout>()
                        .contains_pointer(Some(point), ui)
                );
            }
            app.world_mut()
                .query::<&mut Window>()
                .single_mut(app.world_mut())
                .unwrap()
                .set_cursor_position(Some(point));
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.update();
            let tool = app.world().resource::<OffensiveTool>();
            if hud {
                assert_eq!(
                    tool.draft,
                    vec![MicroHexCoord::new(4, -2)],
                    "legacy bounds outside the displayed dock do not consume a map stroke"
                );
                assert!(tool.stroke);
            } else {
                assert!(
                    tool.draft.is_empty(),
                    "legacy fixtures keep their original blocker"
                );
            }
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &before
            );
            assert!(app.world().resource::<CommandQueue>().is_empty());
        }
    }

    #[test]
    fn hud_offensive_pointer_rejects_visible_panels_and_press_origin_capture() {
        let (state, source) = fixture();
        let before = state.clone();
        let mut app = pointer_app(state, source, true);
        let rect = app
            .world()
            .resource::<crate::hud::HudLayout>()
            .rect(crate::hud::HudPanel::Operations)
            .expect("draft operations controls are retained");
        for (point, captured) in [(rect.center(), false), (Vec2::new(600., 950.), true)] {
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .reset_all();
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            app.world_mut()
                .query::<&mut Window>()
                .single_mut(app.world_mut())
                .unwrap()
                .set_cursor_position(Some(point));
            if captured {
                app.world_mut()
                    .resource_mut::<crate::ui_theme::UiInputCapture>()
                    .activate_for_test();
            }
            app.update();
            assert!(app.world().resource::<OffensiveTool>().draft.is_empty());
            assert!(!app.world().resource::<OffensiveTool>().stroke);
        }
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn hud_offensive_diagnostics_refresh_lazily_without_stale_player_summaries_or_work() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let before = state.clone();
        let work = state.work_diagnostics();
        let mut app = pointer_app(state, source, true);
        app.init_resource::<CommandOutcome>()
            .add_systems(Update, maintain_objectives);
        app.update();
        let cache = app.world().resource::<PreviewCache>();
        assert!(cache.plans.contains_key(&id), "map preview stays available");
        assert!(!cache.plans[&id].diagnostics_current);
        assert!(cache.plans[&id].inspector.is_empty());
        assert!(cache.plans[&id].details.is_empty());
        let preview_revision = cache.revision;
        let tool_revision = app.world().resource::<OffensiveTool>().revision;
        for _ in 0..8 {
            app.update();
        }
        assert_eq!(
            app.world().resource::<PreviewCache>().revision,
            preview_revision
        );
        assert_eq!(
            app.world().resource::<OffensiveTool>().revision,
            tool_revision
        );
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_ownership();
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        assert!(app.world().resource::<PreviewCache>().plans[&id].diagnostics_current);
        assert!(
            !app.world().resource::<PreviewCache>().plans[&id]
                .details
                .is_empty()
        );
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("Posture: Balanced")
        );
        assert_eq!(
            app.world().resource::<PreviewCache>().revision,
            preview_revision
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );

        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_details(crate::hud::HudDetails::Selection);
        crate::hud::refresh_layout(app.world_mut());
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::SetOffensivePosture {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                posture: ech_sim::OffensivePosture::Aggressive,
            });
        app.world_mut().resource_mut::<OffensiveTool>().error =
            Some("Retained command feedback".into());
        let before = app.world().resource::<SimulationResource>().state().clone();
        let work = before.work_diagnostics();
        let tool_revision = app.world().resource::<OffensiveTool>().revision;
        app.update();
        let cache = app.world().resource::<PreviewCache>();
        assert_eq!(
            cache.plans[&id].plan.execution.posture,
            ech_sim::OffensivePosture::Aggressive
        );
        assert!(!cache.plans[&id].diagnostics_current);
        assert!(cache.plans[&id].inspector.is_empty());
        assert!(cache.plans[&id].details.is_empty());
        assert!(
            app.world().resource::<OffensiveTool>().revision > tool_revision,
            "normal player summary invalidation must not depend on diagnostic formatting"
        );
        assert_eq!(
            app.world().resource::<OffensiveTool>().inspector,
            "\nCommand: Retained command feedback"
        );
        let preview_revision = cache.revision;
        app.world_mut()
            .resource_mut::<crate::hud::HudLayout>()
            .open_ownership();
        crate::hud::refresh_layout(app.world_mut());
        app.update();
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("Posture: Aggressive")
        );
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("Command: Retained command feedback")
        );
        assert_eq!(
            app.world().resource::<PreviewCache>().revision,
            preview_revision
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
        assert_eq!(
            app.world()
                .resource::<SimulationResource>()
                .state()
                .work_diagnostics(),
            work
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn execution_controls_queue_commands_and_active_inspection_remains_read_only() {
        use ech_sim::{OffensiveExecutionAction as Action, OffensiveExecutionPhase as Phase};
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let mut tool = OffensiveTool::default();
        tool.open(&state, source);
        let before = state.clone();
        let mut queue = CommandQueue::default();
        tool.execution_action(&state, &mut queue, Action::Execute);
        assert_eq!(state, before);
        for command in queue.drain() {
            state.apply_command(&command);
        }
        assert_eq!(
            state.offensive_plan(id).unwrap().execution.phase,
            Phase::Active
        );
        tool.begin_edit(&state);
        assert!(!tool.drawing);
        let mut app = app_for(state);
        app.world_mut().insert_resource(tool);
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::OffensivePlan);
        for (action, label) in [
            (None, "EXECUTING"),
            (Some(Action::Pause), "PAUSED"),
            (Some(Action::Resume), "EXECUTING"),
            (Some(Action::Cancel), "PLANNED"),
        ] {
            if let Some(action) = action {
                app.world_mut()
                    .resource_mut::<SimulationResource>()
                    .apply_command(&GameCommand::SetOffensiveExecution {
                        issuing_faction: FactionId::SideA,
                        plan_id: id,
                        action,
                    });
            }
            let authority = app.world().resource::<SimulationResource>().state().clone();
            app.update();
            assert!(
                app.world()
                    .resource::<OffensiveTool>()
                    .inspector
                    .contains(label)
            );
            let revision = app.world().resource::<PreviewCache>().revision;
            for _ in 0..8 {
                app.update();
            }
            assert_eq!(app.world().resource::<PreviewCache>().revision, revision);
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &authority
            );
            assert!(app.world().resource::<CommandQueue>().is_empty());
        }
    }

    #[test]
    fn drawing_editing_and_confirmation_only_queue_stable_intent() {
        let (mut state, source) = fixture();
        let baseline = state.clone();
        let mut tool = OffensiveTool::default();
        let mut queue = CommandQueue::default();
        assert!(tool.open(&state, source));
        assert!(tool.drawing);
        tool.sample(&state, Some(MicroHexCoord::new(4, 0)), true);
        tool.sample(&state, Some(MicroHexCoord::new(4, 3)), false);
        assert_eq!(
            tool.draft,
            vec![
                MicroHexCoord::new(4, 0),
                MicroHexCoord::new(4, 1),
                MicroHexCoord::new(4, 2),
                MicroHexCoord::new(4, 3)
            ]
        );
        tool.stroke = false;
        assert!(tool.can_confirm());
        tool.confirm(&state, &mut queue);
        assert_eq!(state, baseline);
        assert_eq!(queue.drain().len(), 1);
        let id = install_plan(&mut state, source);
        assert!(tool.open(&state, source));
        assert_eq!(tool.selected, Some(id));
        assert!(!tool.drawing);
        tool.begin_edit(&state);
        assert!(tool.drawing);
        assert_eq!(tool.selected, Some(id));
        tool.sample(&state, Some(MicroHexCoord::new(5, 0)), true);
        tool.sample(&state, Some(MicroHexCoord::new(5, 1)), false);
        tool.sample(&state, None, false);
        tool.stroke = false;
        assert!(!tool.can_confirm());
        tool.confirm(&state, &mut queue);
        assert!(queue.is_empty());
        tool.cancel_drawing();
        assert_eq!(tool.selected, Some(id));
        assert_eq!(
            state.offensive_plan(id).unwrap().objective_cells,
            vec![MicroHexCoord::new(4, 0), MicroHexCoord::new(4, 1)]
        );
    }

    #[test]
    fn objective_arrow_tracks_formation_focus_without_changing_fixed_plans() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let owner = state.offensive_plan(id).unwrap().owner;
        let before = state.clone();
        let mut app = app_for(state);
        app.update();
        assert_eq!(
            app.world().resource::<ObjectiveLayers>().stamp.unwrap().2,
            None
        );
        app.world_mut()
            .resource_mut::<crate::operational_ui::FormationSelection>()
            .select(owner);
        app.update();
        assert_eq!(
            app.world().resource::<ObjectiveLayers>().stamp.unwrap().2,
            Some(id)
        );
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &before
        );
    }

    #[test]
    fn preview_cache_inspector_and_rendering_are_idle_and_read_only() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let baseline = state.clone();
        let mut app = app_for(state);
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::OffensivePlan);
        {
            let mut tool = app.world_mut().resource_mut::<OffensiveTool>();
            tool.source = Some(source);
            tool.selected = Some(id);
        }
        app.update();
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("PLANNED")
        );
        let revision = app.world().resource::<PreviewCache>().revision;
        let meshes = app.world().resource::<Assets<Mesh>>().len();
        for _ in 0..20 {
            app.update();
        }
        assert_eq!(app.world().resource::<PreviewCache>().revision, revision);
        assert_eq!(app.world().resource::<Assets<Mesh>>().len(), meshes);
        assert_eq!(
            app.world().resource::<SimulationResource>().state(),
            &baseline
        );
        assert!(app.world().resource::<CommandQueue>().is_empty());
    }

    #[test]
    fn enemy_handling_inspection_reports_main_objective_and_tasks_without_planning() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let objective = state.offensive_plan(id).unwrap().objective_cells.clone();
        let mut app = app_for(state);
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::OffensivePlan);
        {
            let mut tool = app.world_mut().resource_mut::<OffensiveTool>();
            tool.source = Some(source);
            tool.selected = Some(id);
        }
        for policy in [
            ech_sim::OffensiveEnemyHandling::ObjectivePriority,
            ech_sim::OffensiveEnemyHandling::Balanced,
            ech_sim::OffensiveEnemyHandling::ReductionPriority,
        ] {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .apply_command(&GameCommand::SetOffensiveEnemyHandling {
                    issuing_faction: FactionId::SideA,
                    plan_id: id,
                    policy,
                });
            let before = app.world().resource::<SimulationResource>().state().clone();
            let work = before.work_diagnostics();
            app.update();
            let inspector = &app.world().resource::<OffensiveTool>().inspector;
            assert!(
                inspector.contains(&format!("Enemy Handling: {}", enemy_handling_label(policy)))
            );
            assert!(inspector.contains("Main objective: 2 fixed cells"));
            assert!(inspector.contains("Local tasks: 0 contain / 0 reduce"));
            let revision = app.world().resource::<PreviewCache>().revision;
            for _ in 0..8 {
                app.update();
            }
            let after = app.world().resource::<SimulationResource>().state();
            assert_eq!(after, &before);
            assert_eq!(after.work_diagnostics(), work);
            assert_eq!(after.offensive_plan(id).unwrap().objective_cells, objective);
            assert_eq!(app.world().resource::<PreviewCache>().revision, revision);
        }
    }

    #[test]
    fn reserve_policy_inspector_refreshes_on_commands_without_running_planners() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let mut app = app_for(state);
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::OffensivePlan);
        {
            let mut tool = app.world_mut().resource_mut::<OffensiveTool>();
            tool.source = Some(source);
            tool.selected = Some(id);
        }
        app.update();
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("Reserve policy: Auto")
        );
        for policy in [
            ech_sim::OffensiveReservePolicy::None,
            ech_sim::OffensiveReservePolicy::Percent10,
            ech_sim::OffensiveReservePolicy::Percent20,
            ech_sim::OffensiveReservePolicy::Percent30,
        ] {
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .apply_command(&GameCommand::SetOffensiveReservePolicy {
                    issuing_faction: FactionId::SideA,
                    plan_id: id,
                    policy,
                });
            let baseline = app.world().resource::<SimulationResource>().state().clone();
            let work = baseline.work_diagnostics();
            app.update();
            assert!(
                app.world()
                    .resource::<OffensiveTool>()
                    .inspector
                    .contains(&format!("Reserve policy: {}", reserve_policy_label(policy)))
            );
            let revision = app.world().resource::<PreviewCache>().revision;
            for _ in 0..8 {
                app.update();
            }
            assert_eq!(app.world().resource::<PreviewCache>().revision, revision);
            assert_eq!(
                app.world().resource::<SimulationResource>().state(),
                &baseline
            );
            assert_eq!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .work_diagnostics(),
                work
            );
        }
        app.world_mut()
            .resource_mut::<SimulationResource>()
            .apply_command(&GameCommand::SetOffensiveExploitationPolicy {
                issuing_faction: FactionId::SideA,
                plan_id: id,
                policy: ech_sim::OffensiveExploitationPolicy::Limited,
            });
        app.update();
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("Exploitation: Limited")
        );
    }

    #[test]
    fn blocked_preview_warning_recovery_and_source_delete_repair_selection() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let original_control = state.control().collect::<Vec<_>>();
        for (cell, _) in &original_control {
            state
                .set_control(*cell, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state.advance_one_tick();
        let mut app = app_for(state.clone());
        app.world_mut()
            .resource_mut::<ToolbarState>()
            .activate(ToolbarContext::OffensivePlan);
        {
            let mut tool = app.world_mut().resource_mut::<OffensiveTool>();
            tool.source = Some(source);
            tool.selected = Some(id);
        }
        app.update();
        assert!(
            app.world()
                .resource::<OffensiveTool>()
                .inspector
                .contains("BLOCKED")
        );
        assert!(
            app.world().resource::<PreviewCache>().plans[&id]
                .preview
                .direction
                .is_none()
        );
        assert!(
            app.world().resource::<ObjectiveLayers>().layers[2]
                .entity()
                .is_none()
        );
        // An unresolved objective still enters editing and retains the same identity.
        app.world_mut()
            .resource_mut::<OffensiveTool>()
            .begin_edit(&state);
        assert!(app.world().resource::<OffensiveTool>().drawing);
        app.world_mut()
            .resource_mut::<OffensiveTool>()
            .cancel_drawing();
        for (cell, control) in original_control {
            state.set_control(cell, control).unwrap();
        }
        state.advance_one_tick();
        app.world_mut()
            .insert_resource(SimulationResource::new(state.clone()));
        app.update();
        assert!(
            app.world().resource::<PreviewCache>().plans[&id]
                .preview
                .direction
                .is_some()
        );
        assert_eq!(app.world().resource::<OffensiveTool>().selected, Some(id));
        state.apply_command(&GameCommand::DeleteFrontLineOrder {
            issuing_faction: FactionId::SideA,
            order_id: source,
        });
        app.world_mut()
            .insert_resource(SimulationResource::new(state));
        app.update();
        assert!(app.world().resource::<OffensiveTool>().selected.is_none());
        assert!(app.world().resource::<PreviewCache>().plans.is_empty());
        assert_ne!(
            app.world().resource::<ToolbarState>().context(),
            ToolbarContext::OffensivePlan
        );
    }

    #[test]
    fn migrated_source_refreshes_cached_preview_without_moving_objective() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let mut cache = PreviewCache::default();
        cache.refresh(&state);
        let objective = cache.plans[&id].plan.clone();
        let prior_source = cache.plans[&id].preview.source_cells.clone();
        let opposing_q = state.front_line_order(source).unwrap().edges()[0]
            .opposing()
            .q();
        let capture = state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .filter(|c| c.q() == opposing_q)
            .collect::<Vec<_>>();
        for cell in capture {
            state
                .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        state.advance_one_tick();
        cache.refresh(&state);
        assert_eq!(cache.plans[&id].plan, objective);
        assert_eq!(
            cache.plans[&id].preview,
            state.offensive_plan_preview(id).unwrap()
        );
        assert_eq!(cache.plans[&id].preview.status, OffensivePlanStatus::Ready);
        assert_ne!(cache.plans[&id].preview.source_cells, prior_source);
        let revision = cache.revision;
        cache.refresh(&state);
        assert_eq!(cache.revision, revision);
    }

    #[test]
    fn hold_diagnostics_explain_actual_estimates_and_posture_without_planning() {
        use ech_sim::{
            OffensiveDecisionReason as Reason, OffensiveLocalDecision, OffensiveParticipant,
        };
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let mut execution = state.offensive_plan(id).unwrap().execution.clone();
        execution.phase = ech_sim::OffensiveExecutionPhase::Active;
        execution.posture = ech_sim::OffensivePosture::Cautious;
        execution.participants = vec![OffensiveParticipant {
            unit_id: ech_sim::UnitId::new(1),
            responsibility: ech_sim::FormationId::new(1),
            source_anchor: MicroHexCoord::new(0, 0),
            objectives: vec![],
            lane: Default::default(),
            status: ech_sim::OffensiveParticipantStatus::Stalled,
            decision: OffensiveLocalDecision {
                reason: Reason::InsufficientEstimatedStrength,
                friendly: ech_sim::FriendlyAttackEstimate {
                    attack_power: 161,
                    ..default()
                },
                enemy: ech_sim::EnemyStrengthEstimate {
                    defence_power: 100,
                    known_defenders: 4,
                },
                required_ratio_percent: 175,
                ..default()
            },
        }];
        let before = execution.clone();
        assert!(holding_diagnostic_text(&execution).contains("161% < 175% required"));
        assert_eq!(execution, before);
        for (reason, expected) in [
            (Reason::InsufficientOrganisation, "current minimum 60%"),
            (Reason::FrontageHold, "commitment ceiling"),
            (Reason::FailedContact, "Pause/Resume"),
            (Reason::ExposedAdvance, "cohesion/exposure"),
            (Reason::NoLegalApproach, "no legal attack or route"),
            (Reason::NoLegalTarget, "no legal local target"),
            (Reason::AlreadyEngaged, "already engaged"),
            (Reason::ManualOverride, "manual orders"),
            (Reason::OutsideLocalResponsibility, "fixed frontage"),
        ] {
            execution.participants[0].decision.reason = reason;
            assert!(holding_diagnostic_text(&execution).contains(expected));
        }
        execution.phase = ech_sim::OffensiveExecutionPhase::Planned;
        assert!(holding_diagnostic_text(&execution).is_empty());
    }

    #[test]
    fn objective_hit_testing_uses_fixed_geometry_and_never_mutates_authority() {
        let (mut state, source) = fixture();
        let id = install_plan(&mut state, source);
        let baseline = state.clone();
        let mut cache = PreviewCache::default();
        cache.refresh(&state);
        let revision = cache.revision;
        let mut projection = OrthographicProjection {
            near: 0.0,
            far: 200.0,
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 80.0,
            },
            ..OrthographicProjection::default_3d()
        };
        projection.update(1280.0, 720.0);
        let camera = Camera {
            computed: ComputedCameraValues {
                clip_from_view: projection.get_clip_from_view(),
                target_info: Some(RenderTargetInfo {
                    physical_size: UVec2::new(1280, 720),
                    scale_factor: 1.0,
                }),
                ..default()
            },
            ..default()
        };
        let transform = GlobalTransform::from(
            Transform::from_xyz(0.0, 100.0, 0.0).looking_at(Vec3::ZERO, Vec3::Z),
        );
        let a = world_cell(&state, MicroHexCoord::new(4, 0)).unwrap();
        let b = world_cell(&state, MicroHexCoord::new(4, 1)).unwrap();
        let cursor = camera.world_to_viewport(&transform, (a + b) * 0.5).unwrap();
        for _ in 0..20 {
            assert_eq!(
                objective_at_cursor(&cache, &state, &camera, &transform, cursor, 5.0),
                Some(id)
            );
        }
        assert_eq!(
            objective_at_cursor(&cache, &state, &camera, &transform, Vec2::ZERO, 5.0),
            None
        );
        assert_eq!(cache.revision, revision);
        assert_eq!(state, baseline);
    }
}
