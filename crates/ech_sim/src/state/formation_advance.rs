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

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
enum AdvanceExecution {
    Point {
        edges: Vec<FrontLineEdge>,
        objective: Box<FrontLineObjectivePreview>,
        released: Vec<(crate::RelocationPlanId, Vec<UnitId>)>,
    },
    Tactical(GroupAreaMoveResult),
}

/// A command proposal, never a new execution controller or movement lease.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FormationAdvanceReview {
    pub formation: FormationId,
    pub(crate) owner: FormationId,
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
            } => {
                edges.is_empty()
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
            } => format!(
                "Capture and hold {target} · {} Battalions · {} line {}{}{} · local exploitation only",
                objective.participants.len(),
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
        self.clone()
            .prepare_advance(formation, faction, destination, append)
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
        );
        if renewed.as_ref() != Ok(review) {
            return rejected(FrontLineObjectiveRejection::StalePreview);
        }
        let result = match &review.execution {
            AdvanceExecution::Tactical(result) => CommandResult::GroupAreaAdvance(result.clone()),
            AdvanceExecution::Point { objective, .. } => {
                // Ordinary offensive admission clears standing frontline routes.
                // Keep their exact progress for the initial approach, or an
                // off-front formation can be held at its origin by gap safety.
                let staging = next.advance_deployment_orders(objective);
                let revision = match next.install_frontline_objective(objective) {
                    Ok(revision) => revision,
                    Err(reason) => return rejected(reason),
                };
                let source = objective.request.source;
                let Some(plan) = next
                    .objective_for_source(source)
                    .and_then(|record| record.offensive_plan)
                else {
                    return rejected(FrontLineObjectiveRejection::AdmissionFailed);
                };
                if !matches!(
                    next.set_offensive_exploitation_policy(
                        review.faction,
                        plan,
                        OffensiveExploitationPolicy::Limited
                    ),
                    OffensivePlanCommandResult::PolicyChanged(_)
                ) {
                    return rejected(FrontLineObjectiveRejection::AdmissionFailed);
                }
                next.stage_advance(plan, staging);
                CommandResult::FrontLineObjective(FrontLineObjectiveCommandResult::Updated {
                    source,
                    revision,
                })
            }
        };
        *self = next;
        result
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
        let members = self.effective_operational_manoeuvre_battalion_ids(owner);
        if members.is_empty() || members.len() > crate::RELOCATION_MAX_PARTICIPANTS {
            return Err("Choose an operational command with 1–512 manoeuvre Battalions.".into());
        }
        let source = self
            .front_line_order_for_formation(owner)
            .map(FrontLineOrder::id);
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
                    return Err("Select the Army responsible for this delegated sector.".into());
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
            AdvanceExecution::Point {
                edges,
                objective: Box::new(objective),
                released,
            }
        };
        Ok(FormationAdvanceReview {
            formation,
            owner,
            faction,
            members,
            destination,
            append,
            membership_revision: self.operational_membership_revision(),
            execution,
        })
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
