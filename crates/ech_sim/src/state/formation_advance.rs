//! Player point advances. Only the renewed transaction on the simulation thread
//! publishes a sector. The existing point objective and combat systems own all
//! subsequent decisions, including loss of contact and recovery.
use super::*;
use crate::{
    FrontLineObjectiveCommandResult, FrontLineObjectiveMode, FrontLineObjectivePreview,
    FrontLineObjectiveRejection, FrontLineObjectiveRequest, FrontLineObjectiveRules,
    FrontLineObjectiveSpec, OffensiveExploitationPolicy, OffensivePlanCommandResult,
};
use serde::{Deserialize, Serialize};

/// Snapshot of the local authority approved by the country actor. The authored
/// source and Corps executor keep their original identities.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct TacticalAdvanceScope {
    pub(crate) formation: FormationId,
    pub(crate) sector: FormationId,
    pub(crate) execution: FrontLineOrderId,
    generation: u64,
    responsibility_revision: u64,
    membership_revision: u64,
    roster_revision: u64,
    source_revision: u64,
    participation_revision: u64,
    positions: Vec<MicroHexCoord>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum AdvanceExecution {
    Point {
        edges: Vec<FrontLineEdge>,
        objective: Box<FrontLineObjectivePreview>,
        released: Vec<(crate::RelocationPlanId, Vec<UnitId>)>,
        scope: Option<TacticalAdvanceScope>,
    },
    Tactical(GroupAreaMoveResult),
}

/// A command proposal, never a new execution controller or movement lease.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FormationAdvanceReview {
    pub formation: FormationId,
    pub(crate) owner: FormationId,
    pub(crate) execution_owner: FormationId,
    approver: Option<String>,
    mode: crate::TacticalAdvanceMode,
    pub(crate) faction: FactionId,
    pub(crate) members: Vec<UnitId>,
    destination: MicroHexCoord,
    append: bool,
    membership_revision: u64,
    execution: AdvanceExecution,
}
impl FormationAdvanceReview {
    #[must_use]
    pub fn command(&self) -> GameCommand {
        GameCommand::OrderFormationAdvance {
            review: Box::new(self.clone()),
        }
    }
    #[must_use]
    pub fn requires_review(&self) -> bool {
        match &self.execution {
            AdvanceExecution::Point {
                edges,
                objective,
                released,
                scope: _,
            } => {
                self.approver.is_some()
                    || edges.is_empty()
                    || !released.is_empty()
                    || objective.request.offensive_handoff.is_some()
                    || objective.objective_revision.is_some()
            }
            AdvanceExecution::Tactical(_) => false,
        }
    }
    #[must_use]
    pub fn summary(&self) -> String {
        let target = format!("({}, {})", self.destination.q(), self.destination.r());
        match &self.execution {
            AdvanceExecution::Point {
                edges,
                objective,
                released,
                scope: _,
            } => format!(
                "Capture and hold {target} - {}/{} eligible Battalions - {} line {}{}{}{} - local exploitation only",
                objective.participants.len(),
                self.members.len(),
                if edges.is_empty() {
                    "keep"
                } else {
                    "establish"
                },
                objective.execution_source,
                if objective.objective_revision.is_some()
                    || objective.request.offensive_handoff.is_some()
                {
                    " · replace current objective/offensive"
                } else {
                    ""
                },
                self.approver
                    .as_ref()
                    .map_or_else(String::new, |name| format!(
                        " - Approve via {name}; other duties retained"
                    )),
                if released.is_empty() {
                    String::new()
                } else {
                    format!(
                        " · end {} {} for {} members",
                        released.len(),
                        if released.len() == 1 {
                            "march"
                        } else {
                            "marches"
                        },
                        released.iter().map(|(_, units)| units.len()).sum::<usize>()
                    )
                }
            ),
            AdvanceExecution::Tactical(result) => format!(
                "{} advance to {target} · {} Battalions",
                if self.append { "Queue" } else { "Tactical" },
                result.assigned.len()
            ),
        }
    }
}

impl GameState {
    /// Called at explicit order input only. The disposable candidate validates
    /// the same frontage allocation and combat admission used at execution.
    pub fn preview_formation_advance(
        &self,
        formation: FormationId,
        faction: FactionId,
        destination: MicroHexCoord,
        append: bool,
    ) -> Result<FormationAdvanceReview, String> {
        self.preview_formation_advance_with_mode(
            formation,
            faction,
            destination,
            append,
            crate::TacticalAdvanceMode::Auto,
        )
    }

    /// Review an explicit tactical coordination mode using the same country-command transaction.
    pub fn preview_formation_advance_with_mode(
        &self,
        formation: FormationId,
        faction: FactionId,
        destination: MicroHexCoord,
        append: bool,
        mode: crate::TacticalAdvanceMode,
    ) -> Result<FormationAdvanceReview, String> {
        let mut candidate = self.clone();
        let review = candidate.prepare_advance(formation, faction, destination, append, mode)?;
        // Confirm explicitly requested geometry on the disposable candidate,
        // and give superior reviews a fully actionable admission result.
        if mode != crate::TacticalAdvanceMode::Auto || review.approver.is_some() {
            candidate
                .execute_prepared_advance(&review)
                .map_err(|reason| format!("{}. {reason}", review.summary()))?;
        }
        Ok(review)
    }

    pub(super) fn admit_formation_advance(
        &mut self,
        review: &FormationAdvanceReview,
    ) -> CommandResult {
        let rejected = |reason| {
            CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Rejected(reason))
        };
        let mut next = self.clone();
        let renewed = next.prepare_advance(
            review.formation,
            review.faction,
            review.destination,
            review.append,
            review.mode,
        );
        if renewed.as_ref() != Ok(review) {
            return rejected(FrontLineObjectiveRejection::StalePreview);
        }
        match next.execute_prepared_advance(review) {
            Ok(result) => {
                *self = next;
                result
            }
            Err(reason) => rejected(reason),
        }
    }

    fn execute_prepared_advance(
        &mut self,
        review: &FormationAdvanceReview,
    ) -> Result<CommandResult, FrontLineObjectiveRejection> {
        let result = match &review.execution {
            AdvanceExecution::Tactical(result) => CommandResult::GroupAreaAdvance(result.clone()),
            AdvanceExecution::Point {
                objective, scope, ..
            } => {
                // Preserve the exact friendly deployment progress for the
                // initial approach before the executor takes ownership.
                let staging = self.advance_deployment_orders(objective);
                let revision = self.install_frontline_objective_scoped(objective, scope.clone())?;
                let source = objective.request.source;
                let plan = self
                    .objective_for_source(source)
                    .and_then(|record| record.offensive_plan)
                    .ok_or(FrontLineObjectiveRejection::AdmissionFailed)?;
                if !matches!(
                    self.set_offensive_exploitation_policy(
                        review.faction,
                        plan,
                        OffensiveExploitationPolicy::Limited
                    ),
                    OffensivePlanCommandResult::PolicyChanged(_)
                ) {
                    return Err(FrontLineObjectiveRejection::AdmissionFailed);
                }
                self.stage_advance(plan, staging);
                if scope
                    .as_ref()
                    .is_some_and(|s| self.advance_is_lower(s.formation))
                    && !self.configure_tactical_advance(plan, review.formation, review.mode)
                {
                    return Err(FrontLineObjectiveRejection::NoCoordinatedApproach);
                }
                CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
                    source,
                    revision,
                })
            }
        };
        Ok(result)
    }

    fn advance_deployment_orders(
        &self,
        preview: &FrontLineObjectivePreview,
    ) -> Vec<(UnitId, MovementOrder, crate::CoverageAssignment)> {
        let source = preview.execution_source;
        let Some(topology) = self.committed_frontage_topology(source) else {
            return Vec::new();
        };
        let Some(component) = topology.primary else {
            return Vec::new();
        };
        let Some(primary) = topology.component(component) else {
            return Vec::new();
        };
        let cells = primary.positions();
        preview.participants.iter().filter_map(|&id| {
            let order = self.order(id)?;
            let target = order.destination()?;
            (matches!(order.source(), MovementPlanSource::FrontLine { order_id, .. } if order_id == source)
                && matches!(order.status(), OrderStatus::Waiting | OrderStatus::Moving)
                && cells.contains(&target)
                && order.remaining_path().iter().all(|&cell| self.coverage_friendly_cell(preview.request.issuing_faction, cell)))
                .then(|| (id, order.clone(), crate::CoverageAssignment { component, target }))
        }).collect()
    }

    fn stage_advance(
        &mut self,
        plan_id: crate::OffensivePlanId,
        staging: Vec<(UnitId, MovementOrder, crate::CoverageAssignment)>,
    ) {
        let Some(mut execution) = self
            .offensive_plan(plan_id)
            .map(|plan| plan.execution.clone())
        else {
            return;
        };
        for (unit, mut order, duty) in staging {
            if self.offensive.controllers.get(&unit) != Some(&plan_id)
                || self.order(unit).is_some_and(|o| o.status().is_active())
            {
                continue;
            }
            order.set_source(MovementPlanSource::OffensivePlan { plan_id });
            self.orders.insert(unit, order);
            self.synchronize_movement_order_index(unit);
            self.recovery_candidates.remove(&unit);
            execution.local_tasks.rejoin_cells.remove(&unit);
            execution.safety.holds.insert(unit, duty);
        }
        self.store_offensive_execution(plan_id, execution);
    }

    fn prepare_advance(
        &mut self,
        formation: FormationId,
        faction: FactionId,
        destination: MicroHexCoord,
        append: bool,
        mode: crate::TacticalAdvanceMode,
    ) -> Result<FormationAdvanceReview, String> {
        self.formation_march_headquarters(formation, faction)
            .map_err(|reason| reason.to_string())?;
        if !self
            .map()
            .get(destination)
            .is_some_and(|tile| tile.is_traversable())
            || self.control_at(destination) == Some(TerritorialControl::Controlled(faction))
        {
            return Err("Choose a traversable objective outside friendly territory.".into());
        }
        // An Army Group directs its closest eligible Army. The Army then
        // delegates to the actual Corps sector, never to individual units.
        let selected = self.oob.formation(formation).ok_or("Unknown formation")?;
        let owner = if selected.kind() == FormationKind::ArmyGroup {
            self.oob
                .effective_children(formation, self.clock.elapsed())
                .iter()
                .filter(|child| {
                    child.kind() == FormationKind::Army
                        && child.is_active()
                        && child.faction() == faction
                })
                .filter_map(|child| {
                    let distance = self
                        .effective_operational_manoeuvre_battalion_ids(child.id())
                        .into_iter()
                        .filter_map(|id| {
                            self.unit(id)
                                .filter(|u| u.is_on_map())
                                .map(|u| u.position().distance_to(destination))
                        })
                        .min()?;
                    Some((distance, child.id()))
                })
                .min()
                .ok_or("No effective Army can take this objective.")?
                .1
        } else {
            formation
        };
        let record = self.oob.formation(owner).ok_or("Command missing")?;
        let tactical = !record.capabilities().can_execute_operations()
            || self.oob.command_node_formation(owner).is_none();
        let lower = matches!(
            record.kind(),
            FormationKind::Regiment | FormationKind::Brigade | FormationKind::Division
        );
        if !lower && mode != crate::TacticalAdvanceMode::Auto {
            return Err("Select a Regiment, Brigade or Division to choose a local coordination mode, or select Auto for higher-command delegation.".into());
        }
        let members = self.effective_operational_manoeuvre_battalion_ids(owner);
        if members.is_empty() || members.len() > crate::RELOCATION_MAX_PARTICIPANTS {
            return Err("Choose an operational command with 1–512 manoeuvre Battalions.".into());
        }
        let source = self
            .front_line_order_for_formation(owner)
            .map(FrontLineOrder::id);
        let delegated_source = source
            .filter(|source| self.command.army_by_child_source.contains_key(source))
            .or_else(|| {
                if source.is_some() {
                    return None;
                }
                let assignments: BTreeSet<_> = members
                    .iter()
                    .filter_map(|id| self.front_line_assignment_by_unit.get(id).copied())
                    .collect();
                (assignments.len() == 1)
                    .then(|| assignments.first().copied())
                    .flatten()
            });
        if let Some(execution) = delegated_source {
            return self.prepare_delegated_advance(
                owner,
                faction,
                destination,
                append,
                mode,
                execution,
            );
        }
        if self.branch_handoff_pending(owner) || self.mission_conflicts_with_formation(owner) {
            return Err("Resolve the pending transfer or separate frontage mission first.".into());
        }
        if members
            .iter()
            .any(|&unit| self.engagement_for_unit(unit).is_some())
        {
            return Err(
                "Combat in progress. Resolve contact before retasking this formation.".into(),
            );
        }
        if source.is_none()
            && (self.formation_has_operational_conflict(owner)
                || members
                    .iter()
                    .any(|id| self.front_line_assignment_by_unit.contains_key(id))
                || self.front_line_orders().any(|line| {
                    self.oob.is_effective_ancestor_of(
                        owner,
                        line.commanding_formation(),
                        self.clock.elapsed(),
                    )
                }))
        {
            return Err(
                "Already on duty. Use the responsible front or Leave Frontline first.".into(),
            );
        }
        if members
            .iter()
            .any(|&id| self.defensive_manual(id) && self.relocation_owner(id).is_none() && !append)
        {
            return Err("Protected individual orders. Finish or clear those orders first.".into());
        }
        let execution = if tactical || append {
            if mode != crate::TacticalAdvanceMode::Auto {
                return Err("Queued or organic direct advances use automatic tactical allocation. Select a command with a local frontline for a coordinated mode.".into());
            }
            // An organic Regiment cannot own a line. A true queued waypoint
            // must preserve existing direct queues and may never displace a lease.
            if !lower
                || source.is_some()
                || members
                    .iter()
                    .any(|&id| self.relocation_owner(id).is_some())
            {
                return Err("Cannot queue through an operation or march. Right-click to review a capture order.".into());
            }
            // Tactical queues use the same depth limit as a point objective.
            self.advance_frontage(destination, faction, 1, false)?;
            let result = self.allocate_group_order(
                &members,
                destination,
                append,
                GroupOrderKind::Advance,
                true,
            );
            if !result.unassigned.is_empty()
                || result.assigned.is_empty()
                || !result
                    .assigned
                    .iter()
                    .any(|unit| unit.destination == destination)
            {
                return Err(
                    "No complete tactical approach. Check terrain, capacity and current orders."
                        .into(),
                );
            }
            AdvanceExecution::Tactical(result)
        } else {
            // Only the selected root can authorise ending its own whole march.
            // Do it on the unpublished candidate before allocating the line so
            // a former hold can receive real approach routes. An Army's lease
            // includes its HQ and siblings outside the executing Corps.
            let mut released = Vec::new();
            if let Some(id) = self.formation_relocation(formation).map(|plan| plan.id)
                && let Some(release) = self.release_advance_march(id, faction)?
            {
                released.push(release);
            }
            let (source, edges) = if let Some(source) = source {
                if self.command.army_by_child_source.contains_key(&source) {
                    return Err("Review the current Army delegation first.".into());
                }
                (source, vec![])
            } else {
                let edges = self.advance_frontage(destination, faction, members.len(), lower)?;
                let command = GameCommand::CreateFrontLineOrder {
                    issuing_faction: faction,
                    commanding_formation: owner,
                    edges: edges.clone(),
                };
                let result = self.army_command(&command).unwrap_or_else(|| {
                    CommandResult::FrontLineOrder(
                        self.create_front_line_order(faction, owner, &edges),
                    )
                });
                let CommandResult::FrontLineOrder(FrontLineCommandResult::Created {
                    order_id, ..
                }) = result
                else {
                    return Err("Cannot establish a coherent local sector. Check HQs and Corps responsibilities.".into());
                };
                (order_id, edges)
            };
            if edges.is_empty() && !released.is_empty() {
                self.reconcile_advance_source(source);
            }
            let mut objective = self.advance_point(faction, source, destination)?;
            // The objective validator admits subordinate handoffs only when
            // the entire lease lies within the actual execution sector.
            if !objective.request.relocation_handoffs.is_empty() {
                for &id in &objective.request.relocation_handoffs {
                    released.push(
                        self.release_advance_march(id, faction)?
                            .ok_or("March already ended.")?,
                    );
                }
                self.reconcile_advance_source(objective.execution_source);
                objective = self.advance_point(faction, source, destination)?;
                if !objective.request.relocation_handoffs.is_empty() {
                    return Err("March responsibilities changed. Review the new sector.".into());
                }
            }
            let scope = if lower {
                Some(self.advance_scope(owner, objective.execution_source).ok_or("The local primary frontage is unresolved. Review the committed line again.")?)
            } else {
                None
            };
            AdvanceExecution::Point {
                edges,
                objective: Box::new(objective),
                released,
                scope,
            }
        };
        let execution_owner = match &execution {
            AdvanceExecution::Point { objective, .. } => self
                .front_line_order(objective.execution_source)
                .ok_or("Execution frontage disappeared.")?
                .commanding_formation(),
            AdvanceExecution::Tactical(_) => owner,
        };
        Ok(FormationAdvanceReview {
            formation,
            owner,
            execution_owner,
            approver: None,
            mode,
            faction,
            members,
            destination,
            append,
            membership_revision: self.operational_membership_revision(),
            execution,
        })
    }

    fn advance_is_lower(&self, formation: FormationId) -> bool {
        self.oob.formation(formation).is_some_and(|record| {
            matches!(
                record.kind(),
                FormationKind::Regiment | FormationKind::Brigade | FormationKind::Division
            )
        })
    }

    fn advance_scope(
        &self,
        formation: FormationId,
        execution: FrontLineOrderId,
    ) -> Option<TacticalAdvanceScope> {
        let line = self.front_line_order(execution)?;
        let owner = line.commanding_formation();
        if !self.oob.formation(formation)?.is_active() || !self.oob.formation(owner)?.is_active() {
            return None;
        }
        let mut sector = formation;
        if formation != owner {
            if !self
                .oob
                .is_effective_ancestor_of(owner, formation, self.clock.elapsed())
            {
                return None;
            }
            while let Some(parent) = self.oob.effective_parent(sector, self.clock.elapsed()) {
                if parent.id() == owner {
                    break;
                }
                sector = parent.id();
            }
        }
        let topology = self.committed_frontage_topology(execution)?;
        if topology.unresolved.is_some() || topology.components.len() != 1 {
            return None;
        }
        let primary = topology.component(topology.primary?)?;
        if primary.kind != crate::FrontComponentKind::Open {
            return None;
        }
        let positions = if sector == owner {
            primary.positions()
        } else if let Some(committed) = topology
            .sectors
            .iter()
            .find(|s| s.formation == sector && s.component == primary.id)
        {
            committed.positions.clone()
        } else {
            // Army delegation owns one exact primary span. Its Corps
            // partitions that committed span by the same effective roster
            // used by deployment, even when component cohorts are absent.
            let effective = self.committed_effective_front_line_result(execution)?;
            let partition = self
                .front_line_subordinate_sector_partition_for_effective(execution, effective)?
                .ok()?;
            let owned = partition
                .sectors()
                .iter()
                .copied()
                .find(|s| s.direct_subordinate() == sector)?;
            partition.positions_for_sector(owned)?.to_vec()
        };
        if positions.is_empty() {
            return None;
        }
        Some(TacticalAdvanceScope {
            formation,
            sector,
            execution,
            generation: topology.generation,
            responsibility_revision: topology.responsibility_revision,
            membership_revision: self.operational_membership_revision(),
            roster_revision: self.manoeuvre_roster_revision,
            source_revision: line.revision(),
            participation_revision: line.participation_revision(),
            positions,
        })
    }

    fn prepare_delegated_advance(
        &self,
        selected: FormationId,
        faction: FactionId,
        destination: MicroHexCoord,
        append: bool,
        mode: crate::TacticalAdvanceMode,
        execution: FrontLineOrderId,
    ) -> Result<FormationAdvanceReview, String> {
        let members = self.effective_operational_manoeuvre_battalion_ids(selected);
        let line = self
            .front_line_order(execution)
            .ok_or("Assigned frontline disappeared. Select the responsible superior.")?;
        let execution_owner = line.commanding_formation();
        let source = self
            .command
            .army_by_child_source
            .get(&execution)
            .copied()
            .unwrap_or(execution);
        let owner = self
            .front_line_order(source)
            .ok_or("Parent frontage disappeared.")?
            .commanding_formation();
        let name = |id| {
            self.oob
                .formation(id)
                .map_or_else(|| id.to_string(), |f| f.technical_label().to_string())
        };
        let approver = if owner == execution_owner {
            name(owner)
        } else {
            format!("{} through {}", name(owner), name(execution_owner))
        };
        let refusal = |reason: &str| {
            format!(
                "{} - {} Battalions - target ({}, {}) - responsible command: {approver}. {reason} Select the superior to review its operation, or use Leave Frontline when safe.",
                name(selected),
                members.len(),
                destination.q(),
                destination.r()
            )
        };
        if append {
            return Err(refusal(
                "A delegated objective requires a reviewed order; release Shift.",
            ));
        }
        if !self.advance_is_lower(selected) && selected != execution_owner {
            return Err(refusal(
                "This selection has no independent tactical task scope.",
            ));
        }
        if line.owning_faction() != faction
            || self.pending_handoff_overlaps_branch(selected, None)
            || self.mission_conflicts_with_formation(selected)
            || self.pending_handoff_overlaps_branch(execution_owner, None)
            || self.mission_conflicts_with_formation(execution_owner)
        {
            return Err(refusal(
                "The parent has a transfer or separate frontage mission underway.",
            ));
        }
        if [source, execution].iter().any(|&id| {
            self.objective_for_source(id)
                .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
                || self.offensive_plan_for_source(id).is_some()
                || self
                    .fallback_for_source(id)
                    .is_some_and(|p| p.phase.holds_responsibility())
        }) {
            return Err(refusal(
                "The superior already has an accepted objective, offensive plan or fallback. Its intent must be resolved first.",
            ));
        }
        let scope = self.advance_scope(selected, execution).ok_or_else(|| {
            refusal("No committed open primary sector belongs to the selected command.")
        })?;
        let nearest = scope
            .positions
            .iter()
            .map(|p| p.distance_to(destination))
            .min()
            .unwrap_or(u64::MAX);
        let primary = self
            .committed_frontage_topology(execution)
            .and_then(|t| t.primary.and_then(|id| t.component(id)))
            .ok_or_else(|| refusal("The Corps' primary is unresolved."))?;
        let nearer_parent_sector = source != execution
            && self
                .committed_frontage_topology(source)
                .and_then(|t| t.primary.and_then(|id| t.component(id)))
                .is_some_and(|primary| {
                    primary
                        .edges
                        .iter()
                        .any(|edge| edge.friendly().distance_to(destination) < nearest)
                });
        if nearest > FrontLineObjectiveRules::LOCAL_RADIUS
            || nearer_parent_sector
            || primary
                .edges
                .iter()
                .any(|edge| edge.friendly().distance_to(destination) < nearest)
        {
            return Err(refusal(
                "The target must be local to this command's assigned primary sector.",
            ));
        }
        let request = FrontLineObjectiveRequest {
            issuing_faction: faction,
            source,
            execution_source: Some(execution),
            objective: FrontLineObjectiveSpec {
                target: destination,
                mode: FrontLineObjectiveMode::CaptureAndHold,
                ..Default::default()
            },
            relocation_handoffs: vec![],
            offensive_handoff: None,
        };
        let objective = self
            .preview_frontline_objective_scoped(request, Some(&scope))
            .map_err(|reason| refusal(&reason.to_string()))?;
        Ok(FormationAdvanceReview {
            formation: selected,
            owner,
            execution_owner,
            approver: Some(format!("{approver} for {}", name(selected))),
            mode,
            faction,
            members,
            destination,
            append,
            membership_revision: self.operational_membership_revision(),
            execution: AdvanceExecution::Point {
                edges: vec![],
                objective: Box::new(objective),
                released: vec![],
                scope: Some(scope),
            },
        })
    }

    pub(super) fn tactical_advance_owner(
        &self,
        plan: crate::OffensivePlanId,
    ) -> Option<FormationId> {
        let objective = self.objective_for_source(self.offensive_plan(plan)?.source)?;
        if objective.offensive_plan != Some(plan)
            || objective.phase == crate::FrontLineObjectivePhase::Cleared
        {
            return None;
        }
        self.tactical_advance_scopes
            .get(&objective.source)
            .map(|s| s.formation)
    }

    fn tactical_scope_stamp_matches(&self, scope: &TacticalAdvanceScope) -> bool {
        scope.membership_revision == self.operational_membership_revision()
            && scope.roster_revision == self.manoeuvre_roster_revision
            && self
                .oob
                .formation(scope.formation)
                .is_some_and(FormationRecord::is_active)
            && self.front_line_order(scope.execution).is_some_and(|line| {
                line.revision() == scope.source_revision
                    && line.participation_revision() == scope.participation_revision
            })
            && self
                .committed_frontage_topology(scope.execution)
                .is_some_and(|topology| {
                    topology.generation == scope.generation
                        && topology.responsibility_revision == scope.responsibility_revision
                })
    }

    pub(super) fn tactical_advance_positions(
        &self,
        plan: crate::OffensivePlanId,
    ) -> Option<Vec<MicroHexCoord>> {
        let objective = self.objective_for_source(self.offensive_plan(plan)?.source)?;
        if objective.offensive_plan != Some(plan)
            || objective.phase == crate::FrontLineObjectivePhase::Cleared
        {
            return None;
        }
        let scope = self.tactical_advance_scopes.get(&objective.source)?;
        Some(if self.tactical_scope_stamp_matches(scope) {
            scope.positions.clone()
        } else {
            self.advance_scope(scope.formation, scope.execution)
                .filter(|current| current.sector == scope.sector)
                .map_or_else(Vec::new, |current| current.positions)
        })
    }

    /// Refresh a material scope change only. A stable committed topology and
    /// effective roster prove the retained partition is still authoritative.
    pub(super) fn refresh_tactical_advance_scope(&mut self, source: FrontLineOrderId) -> bool {
        let Some(scope) = self.tactical_advance_scopes.get(&source) else {
            return true;
        };
        if self.tactical_scope_stamp_matches(scope) {
            return true;
        }
        let Some(current) = self
            .advance_scope(scope.formation, scope.execution)
            .filter(|current| current.sector == scope.sector)
        else {
            return false;
        };
        self.tactical_advance_scopes.insert(source, current);
        true
    }

    pub(crate) fn validate_tactical_advance_scopes(
        &self,
        oob: &crate::OrderOfBattle,
    ) -> Result<(), String> {
        for (&source, scope) in &self.tactical_advance_scopes {
            let objective = self
                .frontline_objectives
                .records
                .get(&source)
                .ok_or("Missing scoped tactical objective")?;
            if objective.phase == crate::FrontLineObjectivePhase::Cleared
                || objective.execution_source != scope.execution
                || scope.positions.is_empty()
                || scope.positions.len() > 65_536
                || scope.positions.iter().collect::<BTreeSet<_>>().len() != scope.positions.len()
                || scope.membership_revision > self.operational_membership_revision()
                || scope.roster_revision > self.manoeuvre_roster_revision
                || self.front_line_order(scope.execution).is_none_or(|line| {
                    scope.source_revision > line.revision()
                        || scope.participation_revision > line.participation_revision()
                })
                || [scope.formation, scope.sector].iter().any(|&id| {
                    oob.formation(id)
                        .is_none_or(|f| f.faction() != objective.faction)
                })
            {
                return Err("Invalid tactical advance scope".into());
            }
        }
        for objective in self.frontline_objectives.records.values() {
            if objective.phase != crate::FrontLineObjectivePhase::Cleared
                && matches!(
                    objective.policy_version,
                    FrontLineObjectiveRules::TACTICAL_CONCENTRATED_VERSION
                        | FrontLineObjectiveRules::TACTICAL_BROAD_VERSION
                )
                && !self.tactical_advance_scopes.contains_key(&objective.source)
            {
                return Err("Missing tactical advance authority".into());
            }
        }
        Ok(())
    }

    /// Validate committed cached positions once at save/restore boundaries.
    /// Stale snapshots are legitimate pending lifecycle evidence; matching
    /// stamps, however, must prove the exact canonical current responsibility.
    pub(super) fn validate_tactical_advance_runtime(&self) -> Result<(), String> {
        for (&source, scope) in &self.tactical_advance_scopes {
            let objective = self
                .frontline_objectives
                .records
                .get(&source)
                .ok_or("Missing scoped tactical objective")?;
            if scope
                .positions
                .iter()
                .any(|&cell| self.map.get(cell).is_none())
            {
                return Err("Tactical scope outside the map".into());
            }
            if self.countries.explicit {
                let country = self.command_formation_country(objective.owner);
                if country.is_none()
                    || self.command_formation_country(scope.formation) != country
                    || self.command_formation_country(objective.execution_owner) != country
                {
                    return Err("Tactical scope crosses country authority".into());
                }
            }
            if self.tactical_scope_stamp_matches(scope)
                && self
                    .advance_scope(scope.formation, scope.execution)
                    .as_ref()
                    != Some(scope)
            {
                return Err(
                    "Tactical scope disagrees with current committed responsibility".into(),
                );
            }
        }
        Ok(())
    }

    fn release_advance_march(
        &mut self,
        id: crate::RelocationPlanId,
        faction: FactionId,
    ) -> Result<Option<(crate::RelocationPlanId, Vec<UnitId>)>, String> {
        let units: Vec<_> = self
            .relocation_plan(id)
            .ok_or("Missing march.")?
            .participants
            .iter()
            .map(|p| p.unit_id)
            .filter(|&u| self.relocation_owner(u) == Some(id))
            .collect();
        if units.is_empty() {
            return Ok(None);
        }
        if !matches!(
            self.cancel_formation_relocation(faction, id),
            crate::RelocationCommandResult::Cancelled { .. }
        ) {
            return Err("Cannot release the current march.".into());
        }
        Ok(Some((id, units)))
    }

    fn reconcile_advance_source(&mut self, source: FrontLineOrderId) {
        let sectors = self.army_delegation(source).map_or_else(
            || vec![source],
            |army| army.children.values().copied().collect(),
        );
        for sector in sectors {
            let _ = self
                .reconcile_front_line_deployment(sector, FrontLineReconcileRequest::membership());
        }
    }

    fn advance_point(
        &self,
        faction: FactionId,
        source: FrontLineOrderId,
        target: MicroHexCoord,
    ) -> Result<FrontLineObjectivePreview, String> {
        let execution = if let Some(delegation) = self.army_delegation(source) {
            delegation
                .children
                .values()
                .copied()
                .filter_map(|id| {
                    let topology = self.committed_frontage_topology(id)?;
                    if topology.unresolved.is_some() || topology.components.len() != 1 {
                        return None;
                    }
                    let nearest = topology
                        .component(topology.primary?)?
                        .edges
                        .iter()
                        .map(|edge| edge.friendly().distance_to(target))
                        .min()?;
                    Some((nearest, id))
                })
                .min()
                .ok_or("No Corps sector for this point.")?
                .1
        } else {
            source
        };
        let mut request = FrontLineObjectiveRequest {
            issuing_faction: faction,
            source,
            execution_source: Some(execution),
            objective: FrontLineObjectiveSpec {
                target,
                mode: FrontLineObjectiveMode::CaptureAndHold,
                ..Default::default()
            },
            relocation_handoffs: vec![],
            offensive_handoff: self
                .offensive_plan_for_source(execution)
                .map(|plan| (plan.id, plan.revision)),
        };
        match self.preview_frontline_objective(request.clone()) {
            Err(FrontLineObjectiveRejection::RelocationHandoffRequired(ids)) => {
                request.relocation_handoffs = ids;
                self.preview_frontline_objective(request)
            }
            result => result,
        }
        .map_err(|reason| reason.to_string())
    }

    /// Inspect at most 61 cells. Grow just one open chain around the contact
    /// nearest the click. A pocket or unrelated boundary cannot be appended
    /// merely because it is inside the search radius.
    fn advance_frontage(
        &self,
        target: MicroHexCoord,
        faction: FactionId,
        size: usize,
        lower: bool,
    ) -> Result<Vec<FrontLineEdge>, String> {
        let friendly =
            |cell| self.control_at(cell) == Some(TerritorialControl::Controlled(faction));
        let mut candidates = vec![];
        for cell in target
            .checked_within_radius(FrontLineObjectiveRules::LOCAL_RADIUS as u32)
            .ok_or("Outside the coordinate domain.")?
            .filter(|&cell| friendly(cell))
        {
            if !self
                .map()
                .get(cell)
                .is_some_and(|tile| tile.is_traversable())
            {
                continue;
            }
            for direction in HexDirection::ALL {
                let Some(opposing) = crate::frontline::offset_coordinate(cell, direction) else {
                    continue;
                };
                if !friendly(opposing)
                    && self
                        .map()
                        .get(opposing)
                        .is_some_and(|tile| tile.is_traversable())
                {
                    candidates.push(FrontLineEdge::new(cell, opposing, direction));
                }
            }
        }
        candidates.sort_by_key(|e| {
            (
                e.opposing().distance_to(target),
                e.friendly().distance_to(target),
                e.physical_edge(),
            )
        });
        let mut chain = vec![*candidates.first().ok_or(
            "Choose an objective within four hexes of friendly contact. Stage the formation first.",
        )?];
        // Keep mutual support across an occupied approach. On open ground a
        // deep point needs depth instead: spreading every Battalion along the
        // initial contact can strand every donor guarding a different flank.
        // Only the initial implicit frontage changes, never an authored sector.
        let distance = chain[0].friendly().distance_to(target);
        let depth = lower
            && distance > 1
            && !target
                .checked_within_radius(FrontLineObjectiveRules::LOCAL_RADIUS as u32)
                .ok_or("Outside the coordinate domain.")?
                .filter(|&cell| cell != target && cell.distance_to(target) < distance)
                .any(|cell| {
                    candidates.iter().any(|edge| {
                        edge.friendly().distance_to(target) == distance
                            && edge.friendly().distance_to(cell) + cell.distance_to(target)
                                == distance
                    }) && self.estimate_enemy_strength(faction, cell).known_defenders > 0
                });
        let width = if depth { size.div_ceil(3) } else { size };
        while chain.len() < width.clamp(1, 13) {
            let next = candidates
                .iter()
                .filter(|e| !chain.contains(e))
                .find_map(|&edge| {
                    for left in [false, true] {
                        let mut proposal = chain.clone();
                        proposal.insert(if left { 0 } else { proposal.len() }, edge);
                        if let Ok(valid) =
                            crate::frontline::validate_front_line_edges(self, faction, &proposal)
                        {
                            return Some(valid);
                        }
                    }
                    None
                });
            let Some(next) = next else { break };
            chain = next;
        }
        Ok(chain)
    }
}
