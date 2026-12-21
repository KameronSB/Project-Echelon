//! Transactional point-objective admission and existing-executor lifecycle.
use super::*;
use crate::{
    FrontLineObjective, FrontLineObjectiveCommandResult as ObjectiveResult,
    FrontLineObjectiveMode as Mode, FrontLineObjectivePhase as Phase, FrontLineObjectivePreview,
    FrontLineObjectiveRejection as Reject, FrontLineObjectiveRequest,
    FrontLineObjectiveRules as Rules, FrontLineObjectiveStatus as Status,
    FrontLineObjectiveWaitReason as Wait,
};

impl GameState {
    /// Passive retained intent, available from its authored or delegated source.
    pub fn objective_for_source(&self, source: FrontLineOrderId) -> Option<&FrontLineObjective> {
        self.frontline_objectives
            .by_execution
            .get(&source)
            .and_then(|owner| self.frontline_objectives.records.get(owner))
            .or_else(|| self.frontline_objectives.records.get(&source))
    }

    pub fn frontline_objectives(&self) -> impl Iterator<Item = &FrontLineObjective> {
        self.frontline_objectives.records.values()
    }

    /// Legacy player operations must explicitly hand off a retained point duty.
    /// Check before Army delegation so a parent cannot bypass its child owner.
    /// Internal point admission and admitted defensive counterattack policies
    /// still use the existing private executor without claiming the point lease.
    pub(super) fn frontline_objective_blocks_offensive_command(
        &self,
        command: &GameCommand,
    ) -> bool {
        let (faction, source, allowed_plan) = match command {
            GameCommand::CreateOffensivePlan {
                issuing_faction,
                source,
                ..
            } => (*issuing_faction, *source, None),
            GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action:
                    crate::OffensiveExecutionAction::Execute | crate::OffensiveExecutionAction::Resume,
            } => {
                let Some(plan) = self.offensive_plan(*plan_id) else {
                    return false;
                };
                (*issuing_faction, plan.source, Some(*plan_id))
            }
            _ => return false,
        };
        let blocks = |source| {
            self.objective_for_source(source).is_some_and(|objective| {
                objective.faction == faction
                    && objective.phase != Phase::Cleared
                    && !(objective.phase == Phase::Capturing
                        && allowed_plan.is_some()
                        && objective.offensive_plan == allowed_plan)
            })
        };
        blocks(source)
            || self
                .army_delegation(source)
                .is_some_and(|delegation| delegation.children.values().copied().any(blocks))
    }

    fn objective_scope_valid(
        &self,
        source: FrontLineOrderId,
        target: MicroHexCoord,
    ) -> Result<(), Reject> {
        if self
            .pending_front_line_reconciliation
            .get(&source)
            .is_some_and(|request| request.projection)
        {
            return Err(Reject::SourceUnresolved);
        }
        let topology = self
            .committed_frontage_topology(source)
            .ok_or(Reject::SourceUnresolved)?;
        if topology.unresolved.is_some() {
            return Err(Reject::SourceUnresolved);
        }
        if topology.components.len() != 1 {
            return Err(Reject::UnsupportedTopology);
        }
        let primary = topology
            .primary
            .and_then(|id| topology.component(id))
            .ok_or(Reject::UnsupportedTopology)?;
        if !primary
            .edges
            .iter()
            .any(|edge| edge.friendly().distance_to(target) <= Rules::LOCAL_RADIUS)
        {
            return Err(Reject::OutsideLocalScope);
        }
        Ok(())
    }

    fn objective_execution_source(
        &self,
        request: &FrontLineObjectiveRequest,
    ) -> Result<FrontLineOrderId, Reject> {
        let line = self
            .front_line_order(request.source)
            .ok_or(Reject::UnknownSource)?;
        if line.owning_faction() != request.issuing_faction {
            return Err(Reject::WrongFaction);
        }
        crate::frontline::validate_owner(
            self,
            line.commanding_formation(),
            request.issuing_faction,
        )
        .map_err(|_| Reject::OwnerUnavailable)?;
        if !self.is_army(line.commanding_formation()) {
            if request
                .execution_source
                .is_some_and(|id| id != request.source)
            {
                return Err(Reject::InvalidExecutionSource);
            }
            self.objective_scope_valid(request.source, request.objective.target)?;
            return Ok(request.source);
        }
        let delegation = self
            .army_delegation(request.source)
            .ok_or(Reject::InvalidExecutionSource)?;
        let candidates = delegation
            .children
            .iter()
            .filter_map(|(formation, source)| {
                (self
                    .oob()
                    .effective_parent(*formation, self.clock().elapsed())
                    .map(FormationRecord::id)
                    == Some(line.commanding_formation())
                    && self
                        .objective_scope_valid(*source, request.objective.target)
                        .is_ok())
                .then_some(*source)
            })
            .collect::<Vec<_>>();
        if let Some(source) = request.execution_source {
            return candidates
                .contains(&source)
                .then_some(source)
                .ok_or(Reject::InvalidExecutionSource);
        }
        if candidates.len() != 1 {
            return Err(Reject::AmbiguousArmyScope);
        }
        candidates
            .first()
            .copied()
            .ok_or(Reject::AmbiguousArmyScope)
    }

    /// No routes, no reservations and no executor mutations occur in preview.
    pub fn preview_frontline_objective(
        &self,
        request: FrontLineObjectiveRequest,
    ) -> Result<FrontLineObjectivePreview, Reject> {
        self.preview_frontline_objective_scoped(request, None)
    }

    pub(super) fn preview_frontline_objective_scoped(
        &self,
        mut request: FrontLineObjectiveRequest,
        scope: Option<&TacticalAdvanceScope>,
    ) -> Result<FrontLineObjectivePreview, Reject> {
        if !(1..=Rules::MAX_HOLDERS).contains(&request.objective.minimum_holders) {
            return Err(Reject::InvalidHolderCount);
        }
        if !self
            .map()
            .get(request.objective.target)
            .is_some_and(|tile| tile.is_traversable())
        {
            return Err(Reject::InvalidTarget);
        }
        if request.objective.mode == Mode::Hold
            && self.control_at(request.objective.target)
                != Some(TerritorialControl::Controlled(request.issuing_faction))
        {
            return Err(Reject::HoldRequiresFriendlyControl);
        }
        request.relocation_handoffs.sort_unstable();
        request.relocation_handoffs.dedup();
        let execution_source = self.objective_execution_source(&request)?;
        let source = self
            .front_line_order(request.source)
            .ok_or(Reject::UnknownSource)?;
        let execution = self
            .front_line_order(execution_source)
            .ok_or(Reject::UnknownSource)?;
        if execution.owning_faction() != request.issuing_faction {
            return Err(Reject::WrongFaction);
        }
        if self
            .frontline_objectives
            .by_execution
            .get(&execution_source)
            .is_some_and(|id| *id != request.source)
        {
            return Err(Reject::ConflictingOperation);
        }
        if self
            .fallback_for_source(execution_source)
            .is_some_and(|plan| plan.phase.holds_responsibility())
        {
            return Err(Reject::ConflictingOperation);
        }
        let mut physical_members = BTreeSet::new();
        let selected = scope.map_or(execution.commanding_formation(), |s| s.formation);
        let mut pending = vec![selected];
        while let Some(id) = pending.pop() {
            let Some(record) = self.oob().formation(id).filter(|record| record.is_active()) else {
                continue;
            };
            physical_members.extend(record.unit());
            physical_members.extend(record.hq_unit());
            pending.extend(
                self.oob()
                    .effective_children(id, self.clock().elapsed())
                    .iter()
                    .map(|record| record.id()),
            );
        }
        let membership = physical_members.into_iter().collect::<Vec<_>>();
        let relocation_owners = membership
            .iter()
            .filter_map(|id| self.relocation_owner(*id).map(|plan| (*id, plan)))
            .collect::<Vec<_>>();
        let required = relocation_owners
            .iter()
            .map(|(_, id)| *id)
            .collect::<BTreeSet<_>>();
        let missing = required
            .iter()
            .filter(|id| !request.relocation_handoffs.contains(id))
            .copied()
            .collect::<Vec<_>>();
        if !missing.is_empty() {
            return Err(Reject::RelocationHandoffRequired(missing));
        }
        for id in &request.relocation_handoffs {
            let plan = self
                .relocation_plan(*id)
                .ok_or(Reject::InvalidRelocationHandoff)?;
            if !required.contains(id)
                || plan.preview.request.issuing_faction != request.issuing_faction
                || plan
                    .preview
                    .participants
                    .iter()
                    .any(|participant| !membership.contains(&participant.unit_id))
            {
                return Err(Reject::InvalidRelocationHandoff);
            }
        }
        let old_objective = self.frontline_objectives.records.get(&request.source);
        if let Some(plan) = self.offensive_plan_for_source(execution_source) {
            let already_owned =
                old_objective.is_some_and(|objective| objective.offensive_plan == Some(plan.id));
            if !already_owned && request.offensive_handoff != Some((plan.id, plan.revision)) {
                return Err(Reject::OffensiveHandoffRequired(plan.id, plan.revision));
            }
            if request
                .offensive_handoff
                .is_some_and(|handoff| handoff != (plan.id, plan.revision))
            {
                return Err(Reject::InvalidOffensiveHandoff);
            }
            if self.command.armies.values().any(|d| {
                d.child_objectives
                    .values()
                    .chain(d.overrides.values())
                    .any(|id| *id == plan.id)
            }) {
                return Err(Reject::ConflictingOperation);
            }
        } else if request.offensive_handoff.is_some() {
            return Err(Reject::InvalidOffensiveHandoff);
        }
        let participants = execution
            .deployment()
            .unit_ids()
            .iter()
            .copied()
            .filter(|id| {
                membership.contains(id)
                    && scope.is_none_or(|scope| {
                        self.committed_frontage_topology(execution_source)
                            .is_some_and(|t| {
                                t.responsibilities.get(id).map_or_else(
                                    || {
                                        self.command
                                            .army_by_child_source
                                            .contains_key(&execution_source)
                                            && t.components.len() == 1
                                    },
                                    |component| Some(*component) == t.primary,
                                )
                            })
                            && self.unit(*id).is_some_and(Unit::is_organised_combat_unit)
                            && !self.defensive_holds_unit(scope.execution, *id)
                            && !self.defensive_manual(*id)
                            && self.engagement_for_unit(*id).is_none()
                            && self.reserve_authority_permits(execution.commanding_formation(), *id)
                            && self.relocation_owner(*id).is_none()
                    })
                    && self.front_line_assignment_by_unit.get(id) == Some(&execution_source)
                    && self.unit(*id).is_some_and(|unit| {
                        unit.role() == UnitRole::Battalion
                            && unit.is_on_map()
                            && unit.strength().value() > 0
                    })
                    && (!self.defensive_manual(*id)
                        || self
                            .relocation_owner(*id)
                            .is_some_and(|plan| required.contains(&plan)))
                    && self.engagement_for_unit(*id).is_none_or(|_| {
                        self.offensive.controllers.get(id).is_some_and(|plan| {
                            request.offensive_handoff.is_some_and(|(id, _)| id == *plan)
                                || old_objective.is_some_and(|o| o.offensive_plan == Some(*plan))
                        })
                    })
            })
            .collect::<Vec<_>>();
        if participants.is_empty() {
            return Err(Reject::NoParticipants);
        }
        if self.frontline_objectives.records.values().any(|other| {
            other.source != request.source
                && other.phase != Phase::Cleared
                && participants
                    .iter()
                    .any(|id| other.participants.contains(id) && !other.released.contains(id))
        }) {
            return Err(Reject::ConflictingOperation);
        }
        let order_revisions = membership
            .iter()
            .map(|id| {
                (
                    *id,
                    self.order(*id).map(MovementOrder::revision),
                    self.destination_intent(*id)
                        .map(DestinationIntent::revision),
                )
            })
            .collect();
        Ok(FrontLineObjectivePreview {
            source_revision: source.revision(),
            source_participation_revision: source.participation_revision(),
            execution_source,
            execution_revision: execution.revision(),
            execution_participation_revision: execution.participation_revision(),
            objective_revision: old_objective.map(|o| o.revision),
            request,
            membership,
            participants,
            order_revisions,
            relocation_owners,
        })
    }

    pub(super) fn admit_frontline_objective(
        &mut self,
        preview: &FrontLineObjectivePreview,
    ) -> ObjectiveResult {
        let current = match self.preview_frontline_objective(preview.request.clone()) {
            Ok(current) => current,
            Err(reason) => return ObjectiveResult::Rejected(reason),
        };
        if current != *preview {
            return ObjectiveResult::Rejected(Reject::StalePreview);
        }
        let mut next = self.clone();
        match next.install_frontline_objective(preview) {
            Ok(revision) => {
                *self = next;
                ObjectiveResult::Updated {
                    source: preview.request.source,
                    revision,
                }
            }
            Err(reason) => ObjectiveResult::Rejected(reason),
        }
    }

    pub(super) fn install_frontline_objective(
        &mut self,
        preview: &FrontLineObjectivePreview,
    ) -> std::result::Result<u64, Reject> {
        self.install_frontline_objective_scoped(preview, None)
    }

    pub(super) fn install_frontline_objective_scoped(
        &mut self,
        preview: &FrontLineObjectivePreview,
        scope: Option<TacticalAdvanceScope>,
    ) -> std::result::Result<u64, Reject> {
        let request = &preview.request;
        let revision = preview
            .objective_revision
            .unwrap_or(0)
            .checked_add(1)
            .ok_or(Reject::IdentityExhausted)?;
        if let Some(previous) = self
            .frontline_objectives
            .records
            .get(&request.source)
            .cloned()
        {
            self.release_frontline_objective_work(&previous);
        }
        for id in &request.relocation_handoffs {
            if !matches!(
                self.cancel_formation_relocation(request.issuing_faction, *id),
                crate::RelocationCommandResult::Cancelled { .. }
            ) {
                return Err(Reject::InvalidRelocationHandoff);
            }
        }
        if let Some(plan) = self
            .offensive_plan_for_source(preview.execution_source)
            .map(|p| p.id)
            && !matches!(
                self.delete_offensive_plan(request.issuing_faction, plan),
                crate::OffensivePlanCommandResult::Deleted(_)
            )
        {
            return Err(Reject::AdmissionFailed);
        }
        let owner = self
            .front_line_order(request.source)
            .ok_or(Reject::UnknownSource)?
            .commanding_formation();
        let execution_owner = self
            .front_line_order(preview.execution_source)
            .ok_or(Reject::UnknownSource)?
            .commanding_formation();
        let created_defence = self.defensive_operation(preview.execution_source).is_none();
        if created_defence {
            let intent = crate::DefensiveIntent {
                counterattacks: false,
                policy: crate::DefensivePolicy::Hold,
                ..Default::default()
            };
            if matches!(
                self.set_defensive_intent(
                    request.issuing_faction,
                    preview.execution_source,
                    Some(intent)
                ),
                crate::DefensiveCommandResult::Rejected(_)
            ) {
                return Err(Reject::AdmissionFailed);
            }
        }
        let capturing = request.objective.mode == Mode::CaptureAndHold
            && self.control_at(request.objective.target)
                != Some(TerritorialControl::Controlled(request.issuing_faction));
        let participants = preview
            .participants
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        let offensive_plan = if capturing {
            let crate::OffensivePlanCommandResult::Created(id) = self.create_point_offensive_plan(
                request.issuing_faction,
                preview.execution_source,
                request.objective.target,
            ) else {
                return Err(Reject::AdmissionFailed);
            };
            if let Some(plan) = self.offensive.records.get_mut(&id) {
                plan.enemy_handling = crate::OffensiveEnemyHandling::ObjectivePriority;
                plan.execution.exploitation_policy = crate::OffensiveExploitationPolicy::None;
            }
            Some(id)
        } else {
            None
        };
        if scope.is_none()
            && let Some(id) = offensive_plan
        {
            self.activate_objective_plan(request.issuing_faction, id, &participants)?;
        }
        let policy_version = if offensive_plan
            .and_then(|id| self.offensive_plan(id))
            .is_some_and(|plan| self.tactical_admission(plan))
        {
            Rules::TACTICAL_REVIEW_VERSION
        } else {
            Rules::VERSION
        };
        self.frontline_objectives.records.insert(
            request.source,
            FrontLineObjective {
                policy_version,
                source: request.source,
                execution_source: preview.execution_source,
                owner,
                execution_owner,
                faction: request.issuing_faction,
                objective: request.objective,
                revision,
                phase: if capturing {
                    Phase::Capturing
                } else {
                    Phase::Holding
                },
                participants,
                released: BTreeSet::new(),
                assigned_holders: BTreeSet::new(),
                holders: BTreeSet::new(),
                offensive_plan,
                secure_started_at: None,
                secure_progress: 0,
                status: if capturing {
                    Status::Capturing
                } else {
                    Status::Waiting(Wait::InsufficientHolders)
                },
                next_hold_decision: 0,
                next_capture_decision: 0,
                hold_attempts: BTreeMap::new(),
                hold_retry_after: BTreeMap::new(),
                hold_blocked: None,
                created_defence,
            },
        );
        self.frontline_objectives
            .by_execution
            .insert(preview.execution_source, request.source);
        if let Some(scope) = scope {
            self.tactical_advance_scopes.insert(request.source, scope);
            if let Some(id) = offensive_plan {
                let participants = &preview.participants.iter().copied().collect();
                self.activate_objective_plan(request.issuing_faction, id, participants)?;
            }
        }
        self.retain_objective_incumbents(request.source);
        self.wake_defensive_source(preview.execution_source);
        self.observe_frontline_objective_progress();
        Ok(revision)
    }

    fn activate_objective_plan(
        &mut self,
        faction: FactionId,
        id: crate::OffensivePlanId,
        participants: &BTreeSet<UnitId>,
    ) -> Result<(), Reject> {
        if !matches!(
            self.set_offensive_execution(faction, id, crate::OffensiveExecutionAction::Execute),
            crate::OffensivePlanCommandResult::ExecutionChanged(_)
        ) {
            return Err(Reject::AdmissionFailed);
        }
        let excluded = self
            .offensive_plan(id)
            .into_iter()
            .flat_map(|p| p.execution.participants.iter())
            .filter(|p| !participants.contains(&p.unit_id))
            .map(|p| p.unit_id)
            .collect::<Vec<_>>();
        for unit in excluded {
            self.release_offensive_participant(id, unit);
        }
        if let Some(plan) = self.offensive.records.get_mut(&id) {
            plan.execution
                .participants
                .retain(|p| participants.contains(&p.unit_id));
        }
        Ok(())
    }

    fn release_frontline_objective_work(&mut self, objective: &FrontLineObjective) {
        for unit in &objective.assigned_holders {
            self.clear_objective_hold_movement(objective.source, objective.revision, *unit);
        }
        if let Some(id) = objective.offensive_plan
            && self
                .offensive_plan(id)
                .is_some_and(|plan| plan.source == objective.execution_source)
        {
            self.delete_offensive_plan(objective.faction, id);
        }
        self.frontline_objectives
            .by_execution
            .remove(&objective.execution_source);
        self.tactical_advance_scopes.remove(&objective.source);
        self.wake_defensive_source(objective.execution_source);
    }

    pub(super) fn clear_objectives_for_deleted_source(&mut self, source: FrontLineOrderId) {
        let objectives = self
            .frontline_objectives
            .records
            .values()
            .filter(|objective| {
                objective.phase != Phase::Cleared
                    && (objective.source == source || objective.execution_source == source)
            })
            .cloned()
            .collect::<Vec<_>>();
        for objective in objectives {
            self.clear_frontline_objective(objective.faction, objective.source, objective.revision);
            if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
                record.status = Status::Suspended;
                record.hold_blocked = Some(Wait::SourceDeleted);
            }
        }
    }

    /// Legacy operation controls remain explicit handoffs. They cannot leave
    /// active point metadata referring to a deleted/cancelled subordinate plan.
    pub(super) fn frontline_objective_operation_result(
        &mut self,
        command: &GameCommand,
        result: &CommandResult,
    ) {
        let cancelled = match (command, result) {
            (
                GameCommand::DeleteOffensivePlan { plan_id, .. },
                CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::Deleted(_)),
            ) => Some(*plan_id),
            (
                GameCommand::SetOffensiveExecution {
                    plan_id,
                    action: crate::OffensiveExecutionAction::Cancel,
                    ..
                },
                CommandResult::OffensivePlan(crate::OffensivePlanCommandResult::ExecutionChanged(
                    _,
                )),
            ) => Some(*plan_id),
            _ => None,
        };
        if let Some(id) = cancelled {
            let objective = self
                .frontline_objectives
                .records
                .values()
                .find(|objective| {
                    objective.phase != Phase::Cleared && objective.offensive_plan == Some(id)
                })
                .cloned();
            if let Some(objective) = objective {
                self.clear_frontline_objective(
                    objective.faction,
                    objective.source,
                    objective.revision,
                );
            }
        }
        if let CommandResult::Defensive(crate::DefensiveCommandResult::Disabled(source)) = result
            && let Some(objective) = self
                .objective_for_source(*source)
                .cloned()
                .filter(|o| o.phase == Phase::Holding)
        {
            for unit in &objective.assigned_holders {
                self.clear_objective_hold_movement(objective.source, objective.revision, *unit);
            }
            if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
                record.assigned_holders.clear();
                record.status = Status::Suspended;
                record.hold_blocked = Some(Wait::DefenceDisabled);
                record.secure_started_at = None;
                record.secure_progress = 0;
            }
        }
    }

    pub(super) fn clear_frontline_objective(
        &mut self,
        faction: FactionId,
        source: FrontLineOrderId,
        revision: u64,
    ) -> ObjectiveResult {
        let Some(objective) = self.objective_for_source(source).cloned() else {
            return ObjectiveResult::Rejected(Reject::UnknownObjective);
        };
        if objective.faction != faction {
            return ObjectiveResult::Rejected(Reject::WrongFaction);
        }
        if objective.revision != revision {
            return ObjectiveResult::Rejected(Reject::StaleObjective);
        }
        let Some(next_revision) = revision.checked_add(1) else {
            return ObjectiveResult::Rejected(Reject::IdentityExhausted);
        };
        self.release_frontline_objective_work(&objective);
        // The conservative defence created at admission becomes the line's
        // ordinary defensive intent. Clearing this optional point duty never
        // erases a later explicit defensive policy or its frontage work.
        if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
            record.revision = next_revision;
            record.phase = Phase::Cleared;
            record.status = Status::Cleared;
            record.assigned_holders.clear();
            record.holders.clear();
            record.secure_started_at = None;
            record.secure_progress = 0;
        }
        ObjectiveResult::Cleared {
            source: objective.source,
            revision: next_revision,
        }
    }

    pub(super) fn point_objective_for_plan(
        &self,
        id: crate::OffensivePlanId,
    ) -> Option<&FrontLineObjective> {
        let plan = self.offensive_plan(id)?;
        self.objective_for_source(plan.source)
            .filter(|o| o.offensive_plan == Some(id) && o.phase == Phase::Capturing)
    }

    /// Capture hands back to retained holding authority before ordinary frontage
    /// can move the physical captor away on the following tick.
    pub(super) fn finish_point_objective_capture(&mut self, id: crate::OffensivePlanId) {
        let Some(objective) = self.point_objective_for_plan(id).cloned() else {
            return;
        };
        if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
            record.phase = Phase::Holding;
            record.status = Status::Waiting(Wait::InsufficientHolders);
            record.hold_blocked = None;
            record.next_hold_decision = 0;
        }
        self.retain_objective_incumbents(objective.source);
        self.wake_defensive_source(objective.execution_source);
    }

    fn retain_objective_incumbents(&mut self, source: FrontLineOrderId) {
        let Some(objective) = self
            .frontline_objectives
            .records
            .get(&source)
            .cloned()
            .filter(|o| o.phase == Phase::Holding)
        else {
            return;
        };
        let observation =
            self.observe_objective_cell(objective.faction, objective.objective.target);
        let ids = observation
            .eligible_holders
            .into_iter()
            .filter(|id| objective.participants.contains(id) && !objective.released.contains(id))
            .take(usize::from(objective.objective.minimum_holders))
            .collect::<BTreeSet<_>>();
        if let Some(record) = self.frontline_objectives.records.get_mut(&source) {
            record.assigned_holders.extend(ids);
        }
    }

    /// Source and membership validation is passive; it never runs projection.
    pub(super) fn refresh_frontline_objective_lifecycle(&mut self) -> Vec<UnitId> {
        let objectives = self
            .frontline_objectives
            .records
            .values()
            .filter(|o| o.phase != Phase::Cleared)
            .cloned()
            .collect::<Vec<_>>();
        let mut changed = Vec::new();
        for objective in objectives {
            let scope = self.tactical_advance_scopes.get(&objective.source);
            let selected = scope.map_or(objective.execution_owner, |s| s.formation);
            let members = self.effective_operational_manoeuvre_battalion_ids(selected);
            // A loan/attachment must leave the snapshot even while a topology update is pending.
            if scope.is_some() {
                for id in objective
                    .participants
                    .iter()
                    .copied()
                    .filter(|id| !objective.released.contains(id) && !members.contains(id))
                {
                    self.release_frontline_objective_participant(objective.source, id);
                    changed.push(id);
                }
            }
            let reason = if self.front_line_order(objective.source).is_none()
                || self.front_line_order(objective.execution_source).is_none()
            {
                Some(Wait::SourceDeleted)
            } else if crate::frontline::validate_owner(
                self,
                objective.execution_owner,
                objective.faction,
            )
            .is_err()
                || (objective.source != objective.execution_source
                    && self
                        .army_delegation(objective.source)
                        .is_none_or(|delegation| {
                            !delegation
                                .children
                                .values()
                                .any(|id| *id == objective.execution_source)
                        }))
            {
                Some(Wait::MembershipChanged)
            } else if self
                .objective_scope_valid(objective.execution_source, objective.objective.target)
                .is_err()
            {
                Some(Wait::SourceUnresolved)
            } else if !self.refresh_tactical_advance_scope(objective.source) {
                Some(Wait::MembershipChanged)
            } else if objective.phase == Phase::Holding
                && self
                    .defensive_operation(objective.execution_source)
                    .is_none()
            {
                Some(Wait::DefenceDisabled)
            } else {
                None
            };
            if let Some(reason) = reason {
                if let Some(id) = objective.offensive_plan
                    && self.offensive_plan(id).is_some_and(|plan| {
                        plan.execution.phase == crate::OffensiveExecutionPhase::Active
                    })
                {
                    changed.extend(self.offensive_execution_affected_units(id));
                    self.set_offensive_execution(
                        objective.faction,
                        id,
                        crate::OffensiveExecutionAction::Pause,
                    );
                }
                for id in &objective.assigned_holders {
                    self.clear_objective_hold_movement(objective.source, objective.revision, *id);
                    changed.push(*id);
                }
                if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
                    record.status = Status::Suspended;
                    record.hold_blocked = Some(reason);
                    record.secure_started_at = None;
                    record.secure_progress = 0;
                }
                continue;
            }
            if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source)
                && record.status == Status::Suspended
            {
                record.status = if record.phase == Phase::Capturing {
                    Status::Capturing
                } else {
                    Status::Waiting(Wait::InsufficientHolders)
                };
                record.hold_blocked = None;
                record.next_hold_decision = 0;
            }
            let now = self.clock().elapsed().value();
            if objective.phase == Phase::Capturing && now >= objective.next_capture_decision {
                if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
                    record.next_capture_decision = now.saturating_add(Rules::CAPTURE_CADENCE);
                }
                self.record_work(crate::WorkMetric::ObjectiveCaptureReconsiderations, 1);
                // The executor still compares all authoritative inputs before
                // planning; a periodic wake never implies a repeated route.
                self.wake_offensive_source(objective.execution_source);
            }
            let removed = objective
                .participants
                .iter()
                .copied()
                .filter(|id| {
                    !members.contains(id)
                        || self.front_line_assignment_by_unit.get(id)
                            != Some(&objective.execution_source)
                })
                .collect::<Vec<_>>();
            for id in removed {
                self.release_frontline_objective_participant(objective.source, id);
                changed.push(id);
            }
        }
        changed
    }

    pub(super) fn release_frontline_objective_participant(
        &mut self,
        source: FrontLineOrderId,
        unit: UnitId,
    ) {
        let Some(objective) = self.frontline_objectives.records.get(&source).cloned() else {
            return;
        };
        self.clear_objective_hold_movement(source, objective.revision, unit);
        if let Some(id) = objective.offensive_plan {
            self.release_offensive_participant(id, unit);
            if let Some(plan) = self.offensive.records.get_mut(&id)
                && let Some(participant) = plan
                    .execution
                    .participants
                    .iter_mut()
                    .find(|p| p.unit_id == unit)
            {
                participant.status = crate::OffensiveParticipantStatus::Removed;
            }
        }
        if let Some(record) = self.frontline_objectives.records.get_mut(&source) {
            record.released.insert(unit);
            record.assigned_holders.remove(&unit);
            record.holders.remove(&unit);
            record.next_hold_decision = 0;
            if record.phase == Phase::Holding
                && record.holders.len() < usize::from(record.objective.minimum_holders)
            {
                record.secure_started_at = None;
                record.secure_progress = 0;
                record.status = Status::Waiting(Wait::NoEligibleSnapshotHolder);
            }
        }
        self.wake_defensive_source(objective.execution_source);
    }

    pub(super) fn frontline_objective_manual_result(&mut self, result: &CommandResult) {
        let ids = match result {
            CommandResult::DestinationIntentSet { unit_id, .. }
            | CommandResult::DestinationIntentAppended { unit_id, .. }
            | CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. }
            | CommandResult::MovementPlanCleared { unit_id, .. }
            | CommandResult::NoMovementPlan(unit_id) => vec![*unit_id],
            CommandResult::GroupAreaAdvance(group) | CommandResult::GroupAreaMove(group) => {
                group.assigned.iter().map(|a| a.unit_id).collect()
            }
            CommandResult::AttackOrder(attack) => attack
                .accepted_active
                .iter()
                .chain(&attack.accepted_reserve)
                .copied()
                .collect(),
            CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted {
                plan_id,
            }) => self
                .relocation_plan(*plan_id)
                .into_iter()
                .flat_map(|p| p.preview.participants.iter())
                .map(|p| p.unit_id)
                .collect(),
            _ => Vec::new(),
        };
        let releases = self
            .frontline_objectives
            .records
            .values()
            .filter(|o| o.phase != Phase::Cleared)
            .flat_map(|o| {
                ids.iter()
                    .filter(|id| o.participants.contains(id) && !o.released.contains(id))
                    .map(|id| (o.source, *id))
            })
            .collect::<Vec<_>>();
        for (source, unit) in releases {
            self.release_frontline_objective_participant(source, unit);
        }
    }

    /// Objective success is a retained operational status, never a terminal game.
    pub(super) fn observe_frontline_objective_progress(&mut self) {
        let capturing = self
            .frontline_objectives
            .records
            .values()
            .filter(|o| o.phase == Phase::Capturing)
            .cloned()
            .collect::<Vec<_>>();
        for objective in capturing {
            let reason = objective
                .offensive_plan
                .and_then(|id| self.offensive_plan(id))
                .map_or(Some(Wait::OffensivePending), |plan| {
                    if plan.execution.phase != crate::OffensiveExecutionPhase::Active {
                        return Some(Wait::OffensivePending);
                    }
                    if plan.execution.suspended.is_some() {
                        return Some(Wait::SourceUnresolved);
                    }
                    let participants = plan
                        .execution
                        .participants
                        .iter()
                        .filter(|p| {
                            !objective.released.contains(&p.unit_id)
                                && p.status != crate::OffensiveParticipantStatus::Removed
                        })
                        .collect::<Vec<_>>();
                    if participants.is_empty() {
                        return Some(Wait::NoEligibleUnit);
                    }
                    if self.tactical_unstaffed_lane(plan) {
                        return Some(Wait::NoEligibleSnapshotHolder);
                    }
                    if participants.iter().any(|p| {
                        (p.status == crate::OffensiveParticipantStatus::Advancing
                            && (!matches!(
                                objective.policy_version,
                                Rules::TACTICAL_REVIEW_VERSION
                                    | Rules::TACTICAL_CONCENTRATED_VERSION
                                    | Rules::TACTICAL_BROAD_VERSION
                            ) || self.order(p.unit_id).is_some_and(|order| {
                                order.status().is_active()
                                    && order.source()
                                        == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                            })))
                            || self.engagement_for_unit(p.unit_id).is_some()
                    }) {
                        return None;
                    }
                    use crate::OffensiveDecisionReason as Reason;
                    // Required frontline holders correctly report FrontageSafety
                    // while another admitted participant may have a viable donor
                    // assignment but insufficient attack strength. Report that
                    // candidate's blocker before the healthy mandatory hold duty.
                    for (decision, wait) in [
                        (Reason::FailedContact, Wait::FailedContact),
                        (
                            Reason::InsufficientEstimatedStrength,
                            Wait::InsufficientAttackStrength,
                        ),
                        (Reason::NoLegalApproach, Wait::RouteUnavailableWithinBudget),
                        (Reason::OutsideLocalResponsibility, Wait::OutsideLocalScope),
                        (Reason::InsufficientOrganisation, Wait::NoEligibleUnit),
                    ] {
                        if participants.iter().any(|p| p.decision.reason == decision) {
                            return Some(wait);
                        }
                    }
                    if participants
                        .iter()
                        .any(|p| p.decision.reason == Reason::FrontageSafety)
                    {
                        return Some(Wait::DonorWouldOpenGap);
                    }
                    Some(Wait::OffensivePending)
                });
            if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source)
                && record.status != Status::Suspended
            {
                record.status = reason.map_or(Status::Capturing, Status::Waiting);
                record.hold_blocked = reason;
            }
        }
        let objectives = self
            .frontline_objectives
            .records
            .values()
            .filter(|o| o.phase == Phase::Holding)
            .cloned()
            .collect::<Vec<_>>();
        for objective in objectives {
            let observation =
                self.observe_objective_cell(objective.faction, objective.objective.target);
            let selected = self
                .tactical_advance_scopes
                .get(&objective.source)
                .map_or(objective.execution_owner, |scope| scope.formation);
            let members = self.effective_operational_manoeuvre_battalion_ids(selected);
            let holders = observation
                .eligible_holders
                .iter()
                .copied()
                .filter(|id| {
                    objective.participants.contains(id)
                        && !objective.released.contains(id)
                        && members.contains(id)
                        && self.front_line_assignment_by_unit.get(id)
                            == Some(&objective.execution_source)
                })
                .collect::<BTreeSet<_>>();
            let scope =
                self.objective_scope_valid(objective.execution_source, objective.objective.target);
            let authority_valid =
                scope.is_ok() && self.refresh_tactical_advance_scope(objective.source);
            let has_defence = self
                .defensive_operation(objective.execution_source)
                .is_some();
            let source_exists = self.front_line_order(objective.source).is_some()
                && self.front_line_order(objective.execution_source).is_some();
            let valid = authority_valid
                && has_defence
                && observation.controlled
                && !observation.is_contested()
                && holders.len() >= usize::from(objective.objective.minimum_holders);
            let now = self.clock().elapsed();
            if let Some(record) = self.frontline_objectives.records.get_mut(&objective.source) {
                record.holders = holders;
                if valid {
                    let start = *record.secure_started_at.get_or_insert(now);
                    record.secure_progress = now.value().saturating_sub(start.value());
                    record.status = if record.secure_progress >= record.objective.secure_ticks {
                        Status::Secured
                    } else {
                        Status::Securing
                    };
                    record.hold_blocked = None;
                } else {
                    record.secure_started_at = None;
                    record.secure_progress = 0;
                    if record.status != Status::Suspended {
                        // Capture can change control after this tick's frontage
                        // reconciliation. Physical holders are already retained,
                        // but securing waits for committed source authority.
                        let reason = if !source_exists {
                            Wait::SourceDeleted
                        } else if let Err(reason) = &scope {
                            match reason {
                                Reject::OutsideLocalScope => Wait::OutsideLocalScope,
                                _ => Wait::SourceUnresolved,
                            }
                        } else if !authority_valid {
                            Wait::MembershipChanged
                        } else if !has_defence {
                            Wait::DefenceDisabled
                        } else if !observation.controlled {
                            Wait::HostileObjective
                        } else if observation.is_contested() {
                            Wait::Contested
                        } else {
                            record.hold_blocked.unwrap_or(Wait::InsufficientHolders)
                        };
                        record.status = Status::Waiting(reason);
                    }
                }
            }
        }
    }
}
