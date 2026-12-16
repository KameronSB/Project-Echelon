//! Army commands delegate to stable Corps scopes; no Army Battalion controller exists.
mod edit;
mod restructure;
#[cfg(test)]
mod sector_tests;

use super::*;
use crate::{
    ArmyDelegation, CommandHierarchyRejection as Rejection,
    OffensivePlanCommandResult as OffensiveResult,
};

impl GameState {
    /// The UI uses this capability to author a bounded Corps objective under an
    /// active Army. Validation and admission remain authoritative commands.
    pub fn corps_can_receive_objective(&self, corps: FormationId) -> bool {
        self.command.armies.values().any(|d| {
            d.child_objectives.contains_key(&corps)
                && !d.overrides.contains_key(&corps)
                && d.offensive
                    .and_then(|id| self.offensive_plan(id))
                    .is_some_and(|p| p.execution.phase == crate::OffensiveExecutionPhase::Active)
        })
    }
    pub fn army_delegation(&self, source: FrontLineOrderId) -> Option<&ArmyDelegation> {
        self.command.armies.get(&source)
    }

    pub(super) fn army_command(&mut self, command: &GameCommand) -> Option<CommandResult> {
        match command {
            GameCommand::ReconsiderArmyResponsibility {
                issuing_faction,
                source,
            } => {
                let mut next = self.clone();
                return Some(
                    match next.reconsider_army_responsibility(*issuing_faction, *source) {
                        Ok(changed) => {
                            *self = next;
                            CommandResult::ArmyResponsibility {
                                source: *source,
                                changed,
                            }
                        }
                        Err(reason) => CommandResult::HierarchyRejected(reason),
                    },
                );
            }
            GameCommand::CreateFrontLineOrder {
                issuing_faction,
                commanding_formation,
                edges,
            }
            | GameCommand::CreateDefensiveFrontLineOrder {
                issuing_faction,
                commanding_formation,
                edges,
            } if self.is_army(*commanding_formation) => {
                let mut next = self.clone();
                let result = next.create_army_frontage(
                    *issuing_faction,
                    *commanding_formation,
                    edges,
                    matches!(command, GameCommand::CreateDefensiveFrontLineOrder { .. }),
                );
                return Some(match result {
                    Ok(result) => {
                        *self = next;
                        CommandResult::FrontLineOrder(result)
                    }
                    Err(reason) => CommandResult::HierarchyRejected(reason),
                });
            }
            GameCommand::SetCorpsObjective {
                issuing_faction,
                corps,
                objective_cells,
            } => {
                let mut next = self.clone();
                return Some(
                    match next.set_corps_objective(*issuing_faction, *corps, objective_cells) {
                        Ok(id) => {
                            *self = next;
                            CommandResult::OffensivePlan(OffensiveResult::Created(id))
                        }
                        Err(reason) => CommandResult::HierarchyRejected(reason),
                    },
                );
            }
            _ => {}
        }
        let source = match command {
            GameCommand::CreateOffensivePlan { source, .. }
            | GameCommand::SetDefensiveIntent { source, .. }
            | GameCommand::CreateFallbackLine { source, .. } => Some(*source),
            // Geometry edits use the same checked transaction for all echelons.
            GameCommand::DeleteFrontLineOrder { order_id, .. } => Some(*order_id),
            GameCommand::SetOffensiveExecution { plan_id, .. }
            | GameCommand::SetOffensivePosture { plan_id, .. }
            | GameCommand::SetOffensiveReservePolicy { plan_id, .. }
            | GameCommand::SetOffensiveExploitationPolicy { plan_id, .. }
            | GameCommand::SetOffensiveEnemyHandling { plan_id, .. }
            | GameCommand::EditOffensivePlan { plan_id, .. }
            | GameCommand::DeleteOffensivePlan { plan_id, .. } => {
                self.offensive_plan(*plan_id).map(|p| p.source)
            }
            GameCommand::SetFallbackExecution { plan_id, .. }
            | GameCommand::EditFallbackLine { plan_id, .. }
            | GameCommand::SupersedeFallbackLine { plan_id, .. } => {
                self.fallback_plan(*plan_id).map(|p| p.source)
            }
            _ => None,
        }?;
        let owner = self.front_line_order(source)?.commanding_formation();
        if !self.is_army(owner) {
            if self
                .command
                .armies
                .values()
                .any(|d| d.children.get(&owner) == Some(&source))
                && matches!(
                    command,
                    GameCommand::DeleteFrontLineOrder { .. }
                        | GameCommand::EditOffensivePlan { .. }
                        | GameCommand::DeleteOffensivePlan { .. }
                )
            {
                return Some(CommandResult::HierarchyRejected(
                    Rejection::OperationalConflict(owner),
                ));
            }
            return None;
        }
        let Some(delegation) = self.command.armies.get(&source).cloned() else {
            return Some(CommandResult::HierarchyRejected(
                Rejection::InvalidHierarchy,
            ));
        };
        let mut next = self.clone();
        Some(match next.delegate_army_command(command, &delegation) {
            Ok(result) => {
                *self = next;
                result
            }
            Err(reason) => CommandResult::HierarchyRejected(reason),
        })
    }

    fn create_army_frontage(
        &mut self,
        faction: FactionId,
        army: FormationId,
        edges: &[crate::FrontLineEdge],
        defensive: bool,
    ) -> Result<FrontLineCommandResult, Rejection> {
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        // Canonical orientation must precede geographical sorting and partitioning.
        // Reversing the same authored chain cannot reverse command ownership.
        let validated = crate::frontline::validate_front_line_edges(self, faction, edges)
            .map_err(|_| Rejection::ChildOperationRejected)?;
        let edges = validated.as_slice();
        let children = self
            .command
            .children
            .get(&army)
            .cloned()
            .unwrap_or_default();
        if children.is_empty()
            || children.iter().any(|id| {
                self.oob.formation(*id).is_none_or(|f| {
                    f.kind() != FormationKind::ArmyCorps
                        || !f.is_active()
                        || !f.capabilities().is_independently_commandable()
                })
            })
        {
            return Err(Rejection::InvalidHierarchy);
        }
        if children.iter().any(|child| {
            self.formation_has_operation(*child)
                || self.front_line_orders.values().any(|line| {
                    line.commanding_formation() == *child
                        || self.oob.is_effective_ancestor_of(
                            *child,
                            line.commanding_formation(),
                            self.clock.elapsed(),
                        )
                })
        }) {
            return Err(Rejection::OperationalConflict(army));
        }
        let mut children = children;
        children.sort_by_key(|id| {
            (
                self.command
                    .summaries
                    .get(id)
                    .and_then(|s| s.anchor)
                    .and_then(|a| {
                        edges
                            .iter()
                            .enumerate()
                            .min_by_key(|(index, edge)| (a.distance_to(edge.friendly()), *index))
                            .map(|(index, _)| index)
                    })
                    .unwrap_or(usize::MAX),
                *id,
            )
        });
        // A repeated friendly cell must remain in one Corps even around a bend.
        let groups = army_frontage_groups(edges);
        let ranges = self.army_scope_ranges(&children, groups.len(), 1)?;
        let result = self.create_front_line_order(faction, army, edges);
        let FrontLineCommandResult::Created {
            order_id: source, ..
        } = result
        else {
            return Err(Rejection::ChildOperationRejected);
        };
        let mut assigned = BTreeMap::new();
        for (child, range) in children.iter().copied().zip(ranges) {
            let scope = groups[range].iter().flatten().copied().collect::<Vec<_>>();
            let FrontLineCommandResult::Created { order_id, .. } =
                self.create_front_line_order(faction, child, &scope)
            else {
                return Err(Rejection::InsufficientScope);
            };
            if defensive {
                self.set_defensive_intent(
                    faction,
                    order_id,
                    Some(crate::DefensiveIntent::default()),
                );
            }
            assigned.insert(child, order_id);
        }
        for child in assigned.values() {
            self.command.army_by_child_source.insert(*child, source);
        }
        self.command.armies.insert(
            source,
            ArmyDelegation {
                army,
                source,
                children: assigned,
                scope_order: children,
                scopes: BTreeMap::new(),
                retained_scopes: BTreeMap::new(),
                scope_generation: None,
                offensive: None,
                child_objectives: BTreeMap::new(),
                overrides: BTreeMap::new(),
                fallback: BTreeMap::new(),
                revision: 1,
            },
        );
        if defensive {
            self.set_defensive_intent(faction, source, Some(crate::DefensiveIntent::default()));
        }
        self.defensive.pending.remove(&source);
        self.synchronise_army_scopes(source);
        // Publish both levels before returning an admitted Army command.
        let delegated = self.command.armies[&source]
            .children
            .values()
            .copied()
            .collect::<Vec<_>>();
        for child in delegated {
            let _ = self.reconcile_front_line_deployment(child, FrontLineReconcileRequest::full());
        }
        self.refresh_operational_summaries();
        Ok(result)
    }

    fn army_scope_ranges(
        &self,
        children: &[FormationId],
        count: usize,
        minimum: usize,
    ) -> Result<Vec<std::ops::Range<usize>>, Rejection> {
        let ranges = army_weighted_ranges(
            &children
                .iter()
                .map(|id| self.army_partition_power(*id))
                .collect::<Vec<_>>(),
            count,
            minimum,
        )?;
        let capacity = children
            .iter()
            .map(|id| self.command.summaries.get(id).map_or(0, |s| s.line_units))
            .collect::<Vec<_>>();
        if capacity.iter().sum::<usize>() < count || capacity.iter().any(|c| *c < minimum) {
            return Ok(ranges);
        }
        // Initial admission only: power weights cannot allocate more physical cells
        // than a Corps can hold when the Army has enough battalions overall.
        let mut lengths = ranges
            .iter()
            .zip(&capacity)
            .map(|(r, cap)| r.len().min(*cap))
            .collect::<Vec<_>>();
        let mut remaining = count - lengths.iter().sum::<usize>();
        for (length, cap) in lengths.iter_mut().zip(capacity) {
            let extra = (cap - *length).min(remaining);
            *length += extra;
            remaining -= extra;
        }
        let mut cursor = 0;
        Ok(lengths
            .into_iter()
            .map(|length| {
                let range = cursor..cursor + length;
                cursor += length;
                range
            })
            .collect())
    }

    pub(super) fn army_delegated_ranges(
        &self,
        delegation: &ArmyDelegation,
        count: usize,
        minimum: usize,
    ) -> Result<Vec<std::ops::Range<usize>>, Rejection> {
        let weights = delegation
            .scope_order
            .iter()
            .map(|child| {
                delegation.scopes.get(child).map_or(1, |edges| {
                    edges
                        .iter()
                        .map(|e| e.friendly())
                        .collect::<BTreeSet<_>>()
                        .len()
                        .max(1)
                }) as u64
            })
            .collect::<Vec<_>>();
        army_weighted_ranges(&weights, count, minimum)
    }

    fn delegate_army_command(
        &mut self,
        command: &GameCommand,
        d: &ArmyDelegation,
    ) -> Result<CommandResult, Rejection> {
        if d.children.keys().any(|child| {
            self.oob
                .effective_parent(*child, self.clock.elapsed())
                .map(FormationRecord::id)
                != Some(d.army)
        }) {
            return Err(Rejection::InvalidHierarchy);
        }
        let children = d.scope_order.clone();
        match command {
            GameCommand::CreateOffensivePlan {
                issuing_faction,
                source,
                objective_cells,
            } => {
                let ranges = self.army_delegated_ranges(d, objective_cells.len(), 2)?;
                let result = self.create_offensive_plan(*issuing_faction, *source, objective_cells);
                let OffensiveResult::Created(id) = result else {
                    return Err(Rejection::ChildOperationRejected);
                };
                let mut objectives = BTreeMap::new();
                for (child, range) in children.iter().zip(ranges) {
                    let OffensiveResult::Created(plan) = self.create_offensive_plan(
                        *issuing_faction,
                        d.children[child],
                        &objective_cells[range],
                    ) else {
                        return Err(Rejection::ChildOperationRejected);
                    };
                    objectives.insert(*child, plan);
                }
                if let Some(record) = self.command.armies.get_mut(source) {
                    record.offensive = Some(id);
                    record.child_objectives = objectives;
                    record.revision += 1;
                }
                Ok(CommandResult::OffensivePlan(result))
            }
            GameCommand::SetOffensiveExecution {
                issuing_faction,
                plan_id,
                action,
            } => {
                let parent = self
                    .offensive_plan(*plan_id)
                    .ok_or(Rejection::ChildOperationRejected)?;
                if parent.faction != *issuing_faction {
                    return Err(Rejection::WrongFaction);
                }
                use crate::{OffensiveExecutionAction as A, OffensiveExecutionPhase as P};
                let phase = match (parent.execution.phase, action) {
                    (P::Planned, A::Execute) | (P::Paused, A::Resume) => P::Active,
                    (P::Active, A::Pause) => P::Paused,
                    (P::Active | P::Paused, A::Cancel) => P::Planned,
                    _ => return Err(Rejection::ChildOperationRejected),
                };
                for (&child, &original) in &d.child_objectives {
                    let plan = d.overrides.get(&child).copied().unwrap_or(original);
                    if self
                        .command
                        .reserves
                        .get(&child)
                        .is_some_and(|r| r.committed.len() != r.participants.len())
                        && phase == P::Active
                    {
                        continue;
                    }
                    let current = self
                        .offensive_plan(plan)
                        .ok_or(Rejection::InvalidHierarchy)?
                        .execution
                        .phase;
                    let child_action = match (current, phase) {
                        (P::Planned, P::Active) => Some(A::Execute),
                        (P::Paused, P::Active) => Some(A::Resume),
                        (P::Active, P::Paused) => Some(A::Pause),
                        (P::Active | P::Paused, P::Planned) => Some(A::Cancel),
                        _ => None,
                    };
                    if let Some(action) = child_action
                        && matches!(
                            self.set_offensive_execution(*issuing_faction, plan, action),
                            OffensiveResult::Rejected(_)
                        )
                    {
                        return Err(Rejection::ChildOperationRejected);
                    }
                    if phase == P::Planned && plan != original {
                        self.set_offensive_execution(*issuing_faction, original, A::Cancel);
                        self.offensive
                            .by_source
                            .insert(d.children[&child], original);
                    }
                }
                if phase == P::Planned
                    && let Some(record) = self.command.armies.get_mut(&d.source)
                {
                    record.overrides.clear();
                    record.revision += 1;
                }
                if let Some(parent) = self.offensive.records.get_mut(plan_id) {
                    parent.execution.phase = phase;
                    parent.revision += 1;
                }
                self.offensive.revision += 1;
                self.command.army_pending.insert(d.source);
                Ok(CommandResult::OffensivePlan(
                    OffensiveResult::ExecutionChanged(*plan_id),
                ))
            }
            GameCommand::SetDefensiveIntent {
                issuing_faction,
                source,
                intent,
            } => {
                for child in d.children.values() {
                    if matches!(
                        self.set_defensive_intent(*issuing_faction, *child, *intent),
                        crate::DefensiveCommandResult::Rejected(_)
                    ) {
                        return Err(Rejection::ChildOperationRejected);
                    }
                }
                let result = self.set_defensive_intent(*issuing_faction, *source, *intent);
                self.defensive.pending.remove(source);
                Ok(CommandResult::Defensive(result))
            }
            GameCommand::EditOffensivePlan {
                issuing_faction,
                plan_id,
                objective_cells,
            } => {
                if !d.overrides.is_empty() {
                    return Err(Rejection::OperationalConflict(d.army));
                }
                let result = self.edit_offensive_plan(*issuing_faction, *plan_id, objective_cells);
                if matches!(result, OffensiveResult::Rejected(_)) {
                    return Err(Rejection::ChildOperationRejected);
                }
                // A Corps admitted during execution holds frontage only. An explicit
                // edit after cancellation may now allocate it a new objective.
                let objectives = self.partition_planned_objective(d)?;
                if objectives != d.child_objectives
                    && let Some(record) = self.command.armies.get_mut(&d.source)
                {
                    record.child_objectives = objectives;
                    record.revision = record.revision.saturating_add(1);
                }
                Ok(CommandResult::OffensivePlan(result))
            }
            GameCommand::CreateFallbackLine {
                issuing_faction,
                source,
                owner,
                cells,
            } => {
                // A fallback transfers the whole duty. An open attack span
                // alone cannot authorise relinquishing a separate pocket.
                if self
                    .committed_frontage_topology(*source)
                    .is_none_or(|t| t.components.len() != 1)
                {
                    return Err(Rejection::OperationalConflict(d.army));
                }
                if *owner != d.army {
                    return Err(Rejection::InvalidHierarchy);
                }
                let ranges = self.army_scope_ranges(&children, cells.len(), 2)?;
                let mut plans = BTreeMap::new();
                for (child, range) in children.iter().zip(ranges) {
                    match self.create_fallback(
                        *issuing_faction,
                        *child,
                        d.children[child],
                        &cells[range],
                        false,
                    ) {
                        crate::FallbackCommandResult::Created(id) => {
                            plans.insert(*child, id);
                        }
                        crate::FallbackCommandResult::Rejected(reason) => {
                            return Err(Rejection::FallbackRejected(reason));
                        }
                        _ => return Err(Rejection::ChildOperationRejected),
                    }
                }
                let next = self
                    .fallback
                    .next_id
                    .checked_add(1)
                    .ok_or(Rejection::IdentityExhausted)?;
                self.fallback.next_id = next;
                let id = crate::FallbackPlanId(next);
                self.fallback.records.insert(
                    id,
                    crate::FallbackPlan {
                        id,
                        source: *source,
                        owner: *owner,
                        faction: *issuing_faction,
                        automatic: false,
                        predecessor: None,
                        successor: None,
                        cells: cells.clone(),
                        facing: Vec::new(),
                        segments: Vec::new(),
                        phase: crate::FallbackPhase::Planned,
                        reason: None,
                        revision: 1,
                        created_at: self.clock.elapsed().value(),
                        released: BTreeSet::new(),
                        last_inputs: None,
                    },
                );
                self.fallback.by_source.insert(*source, id);
                if let Some(record) = self.command.armies.get_mut(source) {
                    record.fallback = plans;
                    record.revision += 1;
                }
                Ok(CommandResult::Fallback(
                    crate::FallbackCommandResult::Created(id),
                ))
            }
            GameCommand::SetFallbackExecution {
                issuing_faction,
                plan_id,
                action,
            } => {
                if self
                    .fallback_plan(*plan_id)
                    .is_none_or(|p| p.faction != *issuing_faction)
                {
                    return Err(Rejection::WrongFaction);
                }
                for plan in d.fallback.values() {
                    if matches!(
                        self.set_fallback_execution(*issuing_faction, *plan, *action),
                        crate::FallbackCommandResult::Rejected(_)
                    ) {
                        return Err(Rejection::ChildOperationRejected);
                    }
                }
                if let Some(parent) = self.fallback.records.get_mut(plan_id) {
                    parent.phase = match action {
                        crate::FallbackAction::Cancel => crate::FallbackPhase::Cancelled,
                        _ => crate::FallbackPhase::Preparing,
                    };
                    parent.revision += 1;
                }
                Ok(CommandResult::Fallback(
                    crate::FallbackCommandResult::Updated(*plan_id),
                ))
            }
            GameCommand::SetOffensivePosture {
                issuing_faction,
                posture,
                ..
            } => {
                for plan in d.child_objectives.values() {
                    self.set_offensive_posture(*issuing_faction, *plan, *posture);
                }
                Ok(self.apply_local_command(None, command))
            }
            GameCommand::SetOffensiveReservePolicy {
                issuing_faction,
                policy,
                ..
            } => {
                for plan in d.child_objectives.values() {
                    self.set_offensive_reserve_policy(*issuing_faction, *plan, *policy);
                }
                Ok(self.apply_local_command(None, command))
            }
            GameCommand::SetOffensiveExploitationPolicy {
                issuing_faction,
                policy,
                ..
            } => {
                for plan in d.child_objectives.values() {
                    self.set_offensive_exploitation_policy(*issuing_faction, *plan, *policy);
                }
                Ok(self.apply_local_command(None, command))
            }
            GameCommand::SetOffensiveEnemyHandling {
                issuing_faction,
                policy,
                ..
            } => {
                for plan in d.child_objectives.values() {
                    self.set_offensive_enemy_handling(*issuing_faction, *plan, *policy);
                }
                Ok(self.apply_local_command(None, command))
            }
            GameCommand::DeleteOffensivePlan {
                issuing_faction, ..
            } => {
                for plan in d.child_objectives.values().chain(d.overrides.values()) {
                    self.delete_offensive_plan(*issuing_faction, *plan);
                }
                let result = self.apply_local_command(None, command);
                if matches!(
                    result,
                    CommandResult::OffensivePlan(OffensiveResult::Rejected(_))
                ) {
                    return Err(Rejection::WrongFaction);
                }
                if let Some(record) = self.command.armies.get_mut(&d.source) {
                    record.offensive = None;
                    record.child_objectives.clear();
                    record.overrides.clear();
                }
                Ok(result)
            }
            GameCommand::DeleteFrontLineOrder {
                issuing_faction, ..
            } => {
                for child in d.children.values() {
                    self.delete_front_line_order(*issuing_faction, *child);
                }
                let result = self.apply_local_command(None, command);
                if matches!(
                    result,
                    CommandResult::FrontLineOrder(FrontLineCommandResult::Rejected(_))
                ) {
                    return Err(Rejection::WrongFaction);
                }
                self.command.armies.remove(&d.source);
                // Child cleanup may queue its Army while this transaction is in progress.
                // Deleted delegation has no remaining authoritative work to reconsider.
                self.command.army_pending.remove(&d.source);
                for child in d.children.values() {
                    self.command.army_by_child_source.remove(child);
                }
                Ok(result)
            }
            // A changed scope must be a deliberate new delegation transaction.
            _ => Err(Rejection::OperationalConflict(d.army)),
        }
    }

    fn set_corps_objective(
        &mut self,
        faction: FactionId,
        corps: FormationId,
        cells: &[MicroHexCoord],
    ) -> Result<crate::OffensivePlanId, Rejection> {
        let source = self
            .command
            .armies
            .iter()
            .find_map(|(source, d)| d.child_objectives.contains_key(&corps).then_some(*source))
            .ok_or(Rejection::InvalidHierarchy)?;
        let d = self.command.armies[&source].clone();
        if d.overrides.contains_key(&corps) {
            return Err(Rejection::OperationalConflict(corps));
        }
        let parent_id = d.offensive.ok_or(Rejection::InvalidHierarchy)?;
        let parent = self
            .offensive_plan(parent_id)
            .ok_or(Rejection::InvalidHierarchy)?;
        if parent.faction != faction {
            return Err(Rejection::WrongFaction);
        }
        if parent.execution.phase != crate::OffensiveExecutionPhase::Active {
            return Err(Rejection::OperationalConflict(corps));
        }
        let original = d.child_objectives[&corps];
        let plan = self
            .offensive_plan(original)
            .ok_or(Rejection::InvalidHierarchy)?;
        let inherited = (
            plan.execution.posture,
            plan.execution.reserve_policy,
            plan.execution.exploitation_policy,
            plan.enemy_handling,
        );
        // Bounded to the delegated lane envelope, plus a two-cell local objective.
        let allowed = plan
            .execution
            .participants
            .iter()
            .flat_map(|p| p.lane.iter().copied())
            .collect::<BTreeSet<_>>();
        if cells.iter().any(|c| {
            !allowed.iter().any(|a| {
                a.distance_to(*c) <= crate::CommandCohesionRules::default().corps_objective_radius
            })
        }) {
            return Err(Rejection::InsufficientScope);
        }
        if !matches!(
            self.set_offensive_execution(faction, original, crate::OffensiveExecutionAction::Pause),
            OffensiveResult::ExecutionChanged(_)
        ) {
            return Err(Rejection::ChildOperationRejected);
        }
        let child_source = d.children[&corps];
        self.offensive.by_source.remove(&child_source);
        let OffensiveResult::Created(id) = self.create_offensive_plan(faction, child_source, cells)
        else {
            return Err(Rejection::ChildOperationRejected);
        };
        if let Some(plan) = self.offensive.records.get_mut(&id) {
            plan.execution.posture = inherited.0;
            plan.execution.reserve_policy = inherited.1;
            plan.execution.exploitation_policy = inherited.2;
            plan.enemy_handling = inherited.3;
        }
        if !matches!(
            self.set_offensive_execution(faction, id, crate::OffensiveExecutionAction::Execute),
            OffensiveResult::ExecutionChanged(_)
        ) {
            return Err(Rejection::ChildOperationRejected);
        }
        if let Some(record) = self.command.armies.get_mut(&source) {
            record.overrides.insert(corps, id);
            record.revision += 1;
        }
        Ok(id)
    }

    pub(super) fn process_army_intent(&mut self) {
        for source in std::mem::take(&mut self.command.army_pending) {
            let Some(d) = self.command.armies.get(&source).cloned() else {
                continue;
            };
            self.record_work(crate::WorkMetric::ArmyReconsiderations, 1);
            for child in d.children.keys() {
                self.record_work(crate::WorkMetric::ArmyChildSummaries, 1);
                let Some(summary) = self.command.summaries.get(child) else {
                    continue;
                };
                if summary.objective_complete
                    && d.offensive
                        .and_then(|id| self.offensive_plan(id))
                        .is_some_and(|p| {
                            p.execution.phase == crate::OffensiveExecutionPhase::Active
                        })
                    && let Some(&override_id) = d.overrides.get(child)
                {
                    let original = d.child_objectives[child];
                    let faction = self.offensive_plan(original).map(|p| p.faction);
                    self.release_offensive_execution(override_id);
                    self.offensive.by_source.insert(d.children[child], original);
                    if let Some(record) = self.command.armies.get_mut(&source) {
                        record.overrides.remove(child);
                        record.revision += 1;
                    }
                    if let Some(faction) = faction {
                        let history = self.offensive_plan(original).map(|p| {
                            (
                                p.execution.failed_contacts.clone(),
                                p.execution.breakthroughs.clone(),
                                p.execution
                                    .participants
                                    .iter()
                                    .filter(|p| {
                                        p.status == crate::OffensiveParticipantStatus::Failed
                                    })
                                    .map(|p| p.unit_id)
                                    .collect::<BTreeSet<_>>(),
                            )
                        });
                        self.set_offensive_execution(
                            faction,
                            original,
                            crate::OffensiveExecutionAction::Resume,
                        );
                        // Automatic subordinate-objective completion is not explicit
                        // reactivation of failed contact or a fresh exploitation budget.
                        if let (Some((failed, breakthroughs, failed_units)), Some(plan)) =
                            (history, self.offensive.records.get_mut(&original))
                        {
                            plan.execution.failed_contacts = failed;
                            plan.execution.breakthroughs = breakthroughs;
                            for participant in &mut plan.execution.participants {
                                if failed_units.contains(&participant.unit_id) {
                                    participant.status = crate::OffensiveParticipantStatus::Failed;
                                }
                            }
                        }
                    }
                }
            }
            if let Some(parent_id) = self.fallback.by_source.get(&source).copied() {
                let phases = d
                    .children
                    .keys()
                    .filter_map(|child| {
                        self.command
                            .summaries
                            .get(child)
                            .and_then(|s| s.fallback_phase)
                    })
                    .collect::<Vec<_>>();
                let phase = if phases.len() != d.fallback.len() || phases.is_empty() {
                    None
                } else if phases.iter().all(|p| *p == crate::FallbackPhase::Complete) {
                    Some(crate::FallbackPhase::Complete)
                } else if phases.contains(&crate::FallbackPhase::Suspended) {
                    Some(crate::FallbackPhase::Suspended)
                } else if phases.iter().any(|p| {
                    matches!(
                        p,
                        crate::FallbackPhase::Executing | crate::FallbackPhase::Establishing
                    )
                }) {
                    Some(crate::FallbackPhase::Executing)
                } else {
                    None
                };
                if let Some(phase) = phase
                    && let Some(plan) = self.fallback.records.get_mut(&parent_id)
                    && plan.phase != phase
                {
                    plan.phase = phase;
                    plan.revision += 1;
                }
            }
            if let Some(id) = d.offensive {
                let reorganising = d.child_objectives.keys().all(|child| {
                    self.command.summaries.get(child).is_some_and(|s| {
                        matches!(
                            s.lifecycle,
                            crate::OffensiveLifecycle::Culminated
                                | crate::OffensiveLifecycle::Reorganising
                        )
                    })
                });
                let lifecycle = if reorganising {
                    crate::OffensiveLifecycle::Reorganising
                } else {
                    crate::OffensiveLifecycle::Executing
                };
                if let Some(parent) = self.offensive.records.get_mut(&id)
                    && parent.execution.reorganisation.lifecycle != lifecycle
                {
                    parent.execution.reorganisation.lifecycle = lifecycle;
                    parent.revision += 1;
                    self.offensive.revision += 1;
                }
                let complete = d.overrides.is_empty()
                    && d.child_objectives.values().all(|id| {
                        self.offensive_plan(*id).is_some_and(|p| {
                            p.execution.phase == crate::OffensiveExecutionPhase::Completed
                        })
                    });
                if complete && let Some(parent) = self.offensive.records.get_mut(&id) {
                    parent.execution.phase = crate::OffensiveExecutionPhase::Completed;
                    parent.revision += 1;
                    self.offensive.revision += 1;
                }
            }
        }
    }
}

fn army_weighted_ranges(
    weights: &[u64],
    count: usize,
    minimum: usize,
) -> Result<Vec<std::ops::Range<usize>>, Rejection> {
    if weights.is_empty() || count < weights.len() * minimum {
        return Err(Rejection::InsufficientScope);
    }
    let total = weights
        .iter()
        .copied()
        .map(|w| u128::from(w.max(1)))
        .sum::<u128>();
    let mut accumulated = 0u128;
    let mut cursor = 0;
    Ok(weights
        .iter()
        .enumerate()
        .map(|(index, weight)| {
            accumulated += u128::from((*weight).max(1));
            let ideal = (count as u128 * accumulated / total) as usize;
            let end = ideal.clamp(
                cursor + minimum,
                count - (weights.len() - index - 1) * minimum,
            );
            let range = cursor..end;
            cursor = end;
            range
        })
        .collect())
}

/// Indivisible edge intervals: a physical friendly window never straddles Corps.
fn army_frontage_groups(edges: &[crate::FrontLineEdge]) -> Vec<Vec<crate::FrontLineEdge>> {
    let last = edges
        .iter()
        .enumerate()
        .map(|(i, e)| (e.friendly(), i))
        .collect::<BTreeMap<_, _>>();
    let mut groups = Vec::new();
    let mut start = 0;
    while start < edges.len() {
        let mut end = last[&edges[start].friendly()];
        let mut cursor = start;
        while cursor <= end {
            end = end.max(last[&edges[cursor].friendly()]);
            cursor += 1;
        }
        groups.push(edges[start..=end].to_vec());
        start = end + 1;
    }
    groups
}

impl GameState {
    fn army_partition_power(&self, child: FormationId) -> u64 {
        let rules = crate::ArmyPartitionRules::default();
        self.command.summaries.get(&child).map_or(1, |s| {
            s.power
                .saturating_mul(rules.total_weight)
                .saturating_add(s.ready_power.saturating_mul(rules.ready_weight))
                .max(1)
        })
    }

    /// Stable allocation follows existing boundary contacts through geometry changes.
    /// Readiness changes do not enter this path; only an explicit command reweights.
    fn preserved_army_ranges(
        &self,
        d: &ArmyDelegation,
        groups: &[Vec<crate::FrontLineEdge>],
    ) -> Result<Vec<std::ops::Range<usize>>, Rejection> {
        if groups.len() < d.scope_order.len() || d.scope_order.is_empty() {
            return Err(Rejection::InsufficientScope);
        }
        if d.retained_scopes.is_empty() {
            return self.army_scope_ranges(&d.scope_order, groups.len(), 1);
        }
        let weights = d
            .scope_order
            .iter()
            .map(|child| {
                d.retained_scopes
                    .get(child)
                    .map_or(1, |edges| army_frontage_groups(edges).len().max(1))
            })
            .collect::<Vec<_>>();
        let total = weights.iter().sum::<usize>().max(1);
        let mut cursor = 0;
        let mut accumulated = 0;
        let mut ranges = Vec::new();
        for (index, child) in d.scope_order.iter().enumerate() {
            accumulated += weights[index];
            let upper = groups.len() - (d.scope_order.len() - index - 1);
            let end = if index + 1 == d.scope_order.len() {
                groups.len()
            } else {
                let previous = d.retained_scopes.get(child).and_then(|edges| edges.last());
                let exact = previous
                    .and_then(|edge| groups.iter().position(|g| g.contains(edge)))
                    .map(|i| i + 1);
                exact
                    .unwrap_or(groups.len() * accumulated / total)
                    .clamp(cursor + 1, upper)
            };
            ranges.push(cursor..end);
            cursor = end;
        }
        Ok(ranges)
    }

    /// If a shrinking front no longer fits every Corps, keep a span only
    /// when *every* surviving edge has exactly its previous owner. Any new
    /// seam, mixed window or reversal would require a new allocation.
    fn contracted_scopes(
        d: &ArmyDelegation,
        groups: &[Vec<FrontLineEdge>],
    ) -> Option<BTreeMap<FormationId, Vec<FrontLineEdge>>> {
        let mut owners = BTreeMap::new();
        for (i, child) in d.scope_order.iter().enumerate() {
            for edge in d.retained_scopes.get(child)? {
                if owners.insert(*edge, i).is_some() {
                    return None;
                }
            }
        }
        let mut result = BTreeMap::<_, Vec<_>>::new();
        let mut previous = 0;
        for group in groups {
            let &i = owners.get(group.first()?)?;
            if i < previous || group.iter().any(|edge| owners.get(edge) != Some(&i)) {
                return None;
            }
            result
                .entry(*d.scope_order.get(i)?)
                .or_default()
                .extend_from_slice(group);
            previous = i;
        }
        Some(result)
    }

    pub(super) fn mission_aware_delegable_primary<'a>(
        &self,
        source: FrontLineOrderId,
        topology: &'a crate::EffectiveFrontageTopology,
    ) -> Option<&'a crate::FrontComponent> {
        if let Some(primary) = topology.delegable_primary() {
            return Some(primary);
        }
        let primary = topology.open_primary()?;
        let covered = topology.components.iter().all(|component| {
            component.id == primary.id
                || component.kind == crate::FrontComponentKind::Closed
                || component.boundary_anchors.iter().all(Option::is_some)
                || self.frontage_missions().any(|mission| {
                    mission.request.source == source
                        && mission.request.component == component.id
                        && mission.request.kind == crate::FrontageMissionKind::HoldSecondary
                        && (mission.status == crate::FrontageMissionStatus::Active
                            || mission.reason == crate::FrontageMissionReason::ProjectionPending)
                        && self.eligible_mission_formation(mission.request.owner, mission.faction)
                        && self.mission_continues_component(mission, topology, component)
                })
        });
        covered.then_some(primary)
    }

    pub(super) fn refresh_mission_parent_scope(&mut self, source: FrontLineOrderId) {
        let has_extra_open = self
            .committed_frontage_topology(source)
            .is_some_and(|t| t.open_primary().is_some() && t.delegable_primary().is_none());
        if has_extra_open && let Some(army) = self.command.armies.get_mut(&source) {
            army.scope_generation = None;
            self.synchronise_army_scopes(source);
        }
    }

    /// Authoritative parent topology changes update exact scopes, never unit composition.
    pub(super) fn synchronise_army_scopes(&mut self, source: FrontLineOrderId) {
        let Some(d) = self.command.armies.get(&source).cloned() else {
            return;
        };
        let Some(topology) = self.committed_frontage_topology(source) else {
            return;
        };
        if d.scope_generation == Some(topology.generation) {
            return;
        }
        let generation = topology.generation;
        let mut scopes = BTreeMap::new();
        if let Some(main) = self.mission_aware_delegable_primary(source, topology)
            && (topology.components.len() == 1 || self.validate_frontage_topology(source).is_ok())
        {
            let groups = army_frontage_groups(&main.edges);
            if let Ok(ranges) = self.preserved_army_ranges(&d, &groups) {
                scopes = d
                    .scope_order
                    .iter()
                    .copied()
                    .zip(ranges)
                    .map(|(child, range)| {
                        (child, groups[range].iter().flatten().copied().collect())
                    })
                    .collect();
            } else if groups.len() < d.scope_order.len() {
                scopes = Self::contracted_scopes(&d, &groups).unwrap_or_default();
            }
        }
        let changed = d
            .children
            .iter()
            .filter_map(|(child, child_source)| {
                (d.scopes.get(child) != scopes.get(child)).then_some(*child_source)
            })
            .collect::<Vec<_>>();
        if let Some(record) = self.command.armies.get_mut(&source) {
            record.scope_generation = Some(generation);
            if scopes.len() == d.children.len() {
                record.retained_scopes = scopes.clone();
            }
            record.scopes = scopes;
            record.revision = record.revision.saturating_add(1);
        }
        for child in changed {
            self.invalidate_army_child_scope(child);
        }
    }

    fn invalidate_army_child_scope(&mut self, source: FrontLineOrderId) {
        if let Some(revision) = self.front_line_projection_revisions.get_mut(&source) {
            *revision = revision.saturating_add(1);
        }
        self.mark_front_line_pending(source, FrontLineReconcileRequest::full());
        self.dirty_command_source(source);
    }

    /// Called only during authoritative reconciliation, before a child cache is used.
    pub(super) fn prepare_army_child_projection(&mut self, source: FrontLineOrderId) {
        let parent = self.command.army_by_child_source.get(&source).copied();
        if let Some(parent) = parent {
            self.commit_front_line_projection(parent);
            self.synchronise_army_scopes(parent);
        }
    }

    /// Exact parent-owned ordinary scope; no independent child projection can add contact.
    pub(super) fn army_child_projection(
        &self,
        source: FrontLineOrderId,
    ) -> Option<EffectiveFrontLineResult> {
        let parent = *self.command.army_by_child_source.get(&source)?;
        let d = self.command.armies.get(&parent)?;
        let child = self.front_line_order(source)?.commanding_formation();
        let current = self.committed_frontage_topology(parent).filter(|t| {
            Some(t.generation) == d.scope_generation
                && self.mission_aware_delegable_primary(parent, t).is_some()
        });
        Some(
            match current
                .and_then(|_| d.scopes.get(&child))
                .filter(|edges| !edges.is_empty())
            {
                Some(edges) => EffectiveFrontLineResult::Resolved {
                    order_id: source,
                    edges: edges.clone(),
                },
                None => EffectiveFrontLineResult::Unresolved {
                    order_id: source,
                    reason: crate::EffectiveFrontLineUnresolvedReason::NoConnectedBoundaryPath,
                },
            },
        )
    }

    /// Read-only, frontage-sized audit. Never projects, searches routes or walks Battalion rosters.
    pub fn army_frontage_audit(
        &self,
        source: FrontLineOrderId,
    ) -> Option<crate::ArmyFrontageAudit> {
        use crate::ArmyFrontageStatus as Status;
        let d = self.command.armies.get(&source)?;
        let topology = self.committed_frontage_topology(source);
        let mut status = match topology {
            None => Status::ProjectionPending,
            Some(t) if t.unresolved.is_some() => Status::Unresolved,
            Some(t) if self.mission_aware_delegable_primary(source, t).is_none() => {
                Status::MultiComponent
            }
            Some(t) if Some(t.generation) != d.scope_generation => Status::ProjectionPending,
            Some(_)
                if self
                    .pending_front_line_reconciliation
                    .get(&source)
                    .is_some_and(|r| r.projection) =>
            {
                Status::ProjectionPending
            }
            Some(_) => Status::Complete,
        };
        let mut owners = BTreeMap::<MicroHexCoord, BTreeSet<FormationId>>::new();
        let mut sectors = Vec::new();
        let mut partition = Vec::new();
        let mut wrong_scope = false;
        for &corps in &d.scope_order {
            let child = *d.children.get(&corps)?;
            let summary = self.operational_summary(corps);
            let fallback_phase = self.fallback_for_source(child).map(|p| p.phase);
            let relinquished =
                fallback_phase.is_some_and(crate::FallbackPhase::holds_responsibility);
            let child_topology = self.committed_frontage_topology(child);
            if !relinquished
                && self
                    .pending_front_line_reconciliation
                    .get(&child)
                    .is_some_and(|r| r.projection)
                && matches!(status, Status::Complete | Status::Fallback)
            {
                status = Status::ProjectionPending;
            }
            let mut edges = Vec::new();
            if relinquished {
                // Released edges still account for their place in the ordered
                // partition, but confer no ordinary authority on a falling-back Corps.
                partition.extend(d.scopes.get(&corps).into_iter().flatten().copied());
                if status == Status::Complete {
                    status = Status::Fallback;
                }
            } else if let Some(t) = child_topology {
                if t.unresolved.is_some() || t.components.len() != 1 {
                    if matches!(status, Status::Complete | Status::Fallback) {
                        status = Status::Unresolved;
                    }
                } else if let Some(c) = t.primary_component() {
                    edges = c.edges.clone();
                    wrong_scope |= edges.is_empty() || d.scopes.get(&corps) != Some(&edges);
                    partition.extend_from_slice(&edges);
                    for edge in &edges {
                        owners.entry(edge.friendly()).or_default().insert(corps);
                    }
                }
            } else if matches!(status, Status::Complete | Status::Fallback) {
                status = Status::ProjectionPending;
            }
            sectors.push(crate::ArmyCorpsSector {
                corps,
                source: child,
                edges,
                coverage_gaps: summary.map_or(0, |s| s.coverage_gaps),
                critical_gaps: summary.map_or(0, |s| s.critical_gaps),
                fallback_phase,
            });
        }
        // Two distinct edges can share a friendly position. An apparently
        // occupied position cannot prove that the whole contact was delegated.
        let mut delegation_gaps = Vec::new();
        if matches!(status, Status::Complete | Status::Fallback)
            && let Some(parent) = topology.and_then(|t| t.primary_component())
            && (wrong_scope || partition != parent.edges)
        {
            let accounted = partition.into_iter().collect::<BTreeSet<_>>();
            delegation_gaps = parent
                .edges
                .iter()
                .filter(|e| !accounted.contains(e))
                .map(|e| e.friendly())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            status = Status::Unresolved;
        }
        let overlaps = owners
            .iter()
            .filter_map(|(p, owner)| (owner.len() > 1).then_some(*p))
            .collect::<Vec<_>>();
        if !delegation_gaps.is_empty() || !overlaps.is_empty() {
            status = Status::DelegationGap;
        }
        Some(crate::ArmyFrontageAudit {
            army: d.army,
            source,
            revision: d.revision,
            status,
            sectors,
            delegation_gaps,
            overlaps,
        })
    }

    fn reconsider_army_responsibility(
        &mut self,
        faction: FactionId,
        source: FrontLineOrderId,
    ) -> Result<bool, Rejection> {
        let Some(d) = self.command.armies.get(&source).cloned() else {
            return Err(Rejection::InvalidHierarchy);
        };
        if self
            .front_line_order(source)
            .is_none_or(|line| line.owning_faction() != faction)
        {
            return Err(Rejection::WrongFaction);
        }
        if self
            .army_frontage_audit(source)
            .is_none_or(|audit| audit.status != crate::ArmyFrontageStatus::Complete)
            || self
                .committed_frontage_topology(source)
                .is_none_or(|t| t.components.len() != 1)
            || d.children.values().any(|child| {
                self.offensive_plan_for_source(*child)
                    .is_some_and(|p| p.execution.phase == crate::OffensiveExecutionPhase::Active)
            })
        {
            return Err(Rejection::OperationalConflict(d.army));
        }
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        let edges = self
            .committed_frontage_topology(source)
            .and_then(|t| t.primary_component())
            .ok_or(Rejection::InsufficientScope)?
            .edges
            .clone();
        let groups = army_frontage_groups(&edges);
        let ideal = self.army_scope_ranges(&d.scope_order, groups.len(), 1)?;
        let mut ranges = self.preserved_army_ranges(&d, &groups)?;
        let mut changed = false;
        // One boundary move per command keeps a valid allocation before seeking finer balance.
        for i in 0..ranges.len().saturating_sub(1) {
            let current = ranges[i].end;
            let desired = ideal[i].end;
            if current == desired {
                continue;
            }
            let (receiver, donor, next) = if current < desired {
                (
                    i,
                    i + 1,
                    current
                        .saturating_add(crate::ArmyPartitionRules::default().maximum_boundary_shift)
                        .min(desired),
                )
            } else {
                (
                    i + 1,
                    i,
                    current
                        .saturating_sub(crate::ArmyPartitionRules::default().maximum_boundary_shift)
                        .max(desired),
                )
            };
            if next <= ranges[i].start || next >= ranges[i + 1].end {
                continue;
            }
            let receiver_summary = self.operational_summary(d.scope_order[receiver]);
            let donor_summary = self.operational_summary(d.scope_order[donor]);
            // The gaining Corps must have surplus; the losing Corps keeps at least one window.
            let gained = groups[current.min(next)..current.max(next)]
                .iter()
                .flatten()
                .map(|e| e.friendly())
                .collect::<BTreeSet<_>>()
                .len() as u64;
            let required =
                gained.saturating_mul(crate::FrontageCoverageRules::default().minimum_window_power);
            if receiver_summary.is_none_or(|s| {
                s.coverage_gaps > 0
                    || s.ready_power == 0
                    || s.coverage_assigned_power
                        < s.coverage_required_power.saturating_add(required)
            }) || donor_summary.is_none_or(|s| s.coverage_gaps == 0)
            {
                continue;
            }
            ranges[i].end = next;
            ranges[i + 1].start = next;
            changed = true;
            break;
        }
        if !changed {
            return Ok(false);
        }
        let scopes = d
            .scope_order
            .iter()
            .copied()
            .zip(ranges)
            .map(|(child, range)| {
                (
                    child,
                    groups[range].iter().flatten().copied().collect::<Vec<_>>(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let affected = d
            .children
            .iter()
            .filter_map(|(child, child_source)| {
                (d.scopes.get(child) != scopes.get(child)).then_some(*child_source)
            })
            .collect::<Vec<_>>();
        let before_critical = self.army_critical_windows(&affected);
        if let Some(record) = self.command.armies.get_mut(&source) {
            record.scopes = scopes.clone();
            record.retained_scopes = scopes;
            record.revision = record.revision.saturating_add(1);
        }
        for &child in &affected {
            self.invalidate_army_child_scope(child);
            let _ = self.reconcile_front_line_deployment(child, FrontLineReconcileRequest::full());
        }
        // The command transaction discards every change if a shifted boundary opens
        // a new/worse Critical window. Local coverage owns any accepted repair.
        if self
            .army_critical_windows(&affected)
            .iter()
            .any(|(anchor, missing)| {
                before_critical
                    .get(anchor)
                    .is_none_or(|before| missing > before)
            })
        {
            return Err(Rejection::UnsafeResponsibilityChange);
        }
        self.refresh_operational_summaries();
        Ok(true)
    }

    fn army_critical_windows(&self, sources: &[FrontLineOrderId]) -> BTreeMap<MicroHexCoord, u64> {
        sources
            .iter()
            .filter_map(|source| self.frontage_coverage_observation(*source))
            .flat_map(|observation| observation.windows)
            .filter(|w| w.condition == crate::FrontageCoverageCondition::CriticalGap)
            .map(|w| {
                (
                    w.anchor,
                    w.required_power
                        .saturating_sub(w.present_power.saturating_add(w.incoming_power)),
                )
            })
            .collect()
    }
}
