//! Explicit changes to a delegated line. The command transaction owns rollback.
use super::*;
use crate::{ArmyFrontageStatus, OffensiveExecutionPhase as Phase, OffensivePlanId};

const GEOMETRY: &str =
    "The Army needs one resolved, contiguous front. Resolve frontage warnings first.";
const CAPACITY: &str =
    "The neighbouring Corps cannot cover the vacated sector. Reinforce them first.";
const OBJECTIVE: &str =
    "The Army objective needs two cells per Corps. Extend the objective before changing sectors.";
const LIVE_LANE: &str =
    "Cancel execution before withdrawing this Corps. The Army objective will stay in place.";

impl GameState {
    /// Called on an unpublished command candidate, after structural admission
    /// and checks for combat, reserved units and conflicting orders.
    pub(in crate::state) fn amend_army_sector(
        &mut self,
        source: FrontLineOrderId,
        corps: FormationId,
        join: bool,
    ) -> Result<(), &'static str> {
        let mut d = self
            .army_delegation(source)
            .cloned()
            .ok_or("Select an Army front with delegated sectors.")?;
        let faction = self
            .front_line_order(source)
            .ok_or(GEOMETRY)?
            .owning_faction();
        if d.children.contains_key(&corps) == join {
            return Err(if join {
                "This Corps already holds an Army sector."
            } else {
                "This Corps has no sector on this front."
            });
        }
        if self.oob.formation(corps).is_none_or(|f| {
            f.faction() != faction
                || f.kind() != FormationKind::ArmyCorps
                || !f.is_active()
                || !f.capabilities().is_independently_commandable()
        }) || d.children.keys().chain([&corps]).any(|id| {
            self.oob
                .effective_parent(*id, self.clock.elapsed())
                .map(FormationRecord::id)
                != Some(d.army)
        }) {
            return Err("Assign an active Corps directly to this Army first.");
        }
        if self.fallback_for_source(source).is_some_and(|p| {
            p.phase.holds_responsibility() || p.phase == crate::FallbackPhase::Planned
        }) {
            return Err("Cancel the Army fallback before changing sectors.");
        }
        if self
            .army_frontage_audit(source)
            .is_none_or(|a| a.status != ArmyFrontageStatus::Complete)
            || self
                .committed_frontage_topology(source)
                .is_none_or(|t| t.components.len() != 1)
        {
            return Err(GEOMETRY);
        }
        let phase = d
            .offensive
            .map(|id| {
                self.offensive_plan(id)
                    .map(|p| p.execution.phase)
                    .ok_or(GEOMETRY)
            })
            .transpose()?;
        if !join && let Some(&id) = d.child_objectives.get(&corps) {
            let lane = self.offensive_plan(id).ok_or(GEOMETRY)?;
            match phase {
                Some(Phase::Active | Phase::Paused) => return Err(LIVE_LANE),
                _ if matches!(lane.execution.phase, Phase::Active | Phase::Paused) => {
                    return Err("Cancel the Corps attack before releasing its sector.");
                }
                Some(Phase::Completed) => {
                    return Err(
                        "Clear the completed Army objective before withdrawing this Corps.",
                    );
                }
                _ => {}
            }
        }
        self.refresh_command_graph();
        self.refresh_operational_summaries();
        let previous = d.scopes.clone();
        if join {
            if self.front_line_orders().any(|line| {
                let other = line.commanding_formation();
                other == corps
                    || self
                        .oob
                        .is_effective_ancestor_of(corps, other, self.clock.elapsed())
            }) {
                return Err("Release the Corps and its subordinates from their other front first.");
            }
            self.split_army_sector(&mut d, corps)?;
        } else {
            self.merge_army_sector(&mut d, corps)?;
        }
        let changed = |id: &FormationId| previous.get(id) != d.scopes.get(id);
        let mut before = Vec::new();
        for (&child, &line) in &d.children {
            if !changed(&child) {
                continue;
            }
            if d.overrides.contains_key(&child) {
                return Err("Finish the local Corps attack before changing its sector.");
            }
            if self
                .objective_for_source(line)
                .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
            {
                return Err("Clear the point objective on the affected sector first.");
            }
            if self.fallback_for_source(line).is_some_and(|p| {
                p.phase.holds_responsibility() || p.phase == crate::FallbackPhase::Planned
            }) {
                return Err("Cancel the affected Corps fallback before changing sectors.");
            }
            if self
                .offensive_plan_for_source(line)
                .is_some_and(|p| Some(&p.id) != d.child_objectives.get(&child))
            {
                return Err("Clear the independent Corps attack before changing its sector.");
            }
            before.push(line);
        }
        let critical = self.army_critical_windows(&before);
        if join {
            let scope = d.scopes.get(&corps).ok_or(GEOMETRY)?;
            let FrontLineCommandResult::Created { order_id, .. } =
                self.create_front_line_order(faction, corps, scope)
            else {
                return Err("The Corps cannot take this sector. Check its command and frontage.");
            };
            d.children.insert(corps, order_id);
            self.command.army_by_child_source.insert(order_id, source);
            if let Some(intent) = self.defensive_operation(source).map(|r| r.intent)
                && matches!(
                    self.set_defensive_intent(faction, order_id, Some(intent)),
                    crate::DefensiveCommandResult::Rejected(_)
                )
            {
                return Err("The Corps cannot accept the Army's defensive orders.");
            }
        } else {
            let line = d.children.remove(&corps).ok_or(GEOMETRY)?;
            d.child_objectives.remove(&corps);
            d.fallback.remove(&corps);
            self.command.army_by_child_source.remove(&line);
            if !matches!(
                self.delete_front_line_order_only(faction, line),
                FrontLineCommandResult::Deleted { .. }
            ) {
                return Err("The Corps could not release its current sector.");
            }
            self.command.dirty.insert(corps);
        }
        let affected = d
            .children
            .iter()
            .filter_map(|(&id, &line)| changed(&id).then_some(line))
            .collect::<Vec<_>>();
        // Never enrol new attackers in an executing or paused plan. Its lanes,
        // commitments, failed contacts and participants remain the accepted snapshot.
        if phase == Some(Phase::Planned) {
            d.child_objectives = self.partition_planned_objective(&d).map_err(|r| match r {
                Rejection::InsufficientScope => OBJECTIVE,
                _ => "Cancel any independent Corps attack before changing the planned objective.",
            })?;
        }
        d.retained_scopes.clone_from(&d.scopes);
        d.revision = d.revision.saturating_add(1);
        self.command.armies.insert(source, d);
        for &line in &affected {
            self.invalidate_army_child_scope(line);
            let _ = self.reconcile_front_line_deployment(line, FrontLineReconcileRequest::full());
            let assigned = self
                .front_line_order(line)
                .ok_or(GEOMETRY)?
                .deployment()
                .unit_ids();
            if assigned.is_empty()
                || assigned
                    .iter()
                    .any(|id| self.front_line_assignment_by_unit.get(id) != Some(&line))
            {
                return Err("Assign available Battalions to each affected Corps first.");
            }
            let coverage = self
                .frontage_coverage_observation(line)
                .filter(|c| c.resolved)
                .ok_or(GEOMETRY)?;
            if !join
                && assigned
                    .iter()
                    .filter(|id| {
                        self.unit(**id)
                            .is_some_and(|u| u.is_organised_combat_unit())
                    })
                    .count()
                    < coverage.windows.len()
            {
                return Err(CAPACITY);
            }
        }
        if self
            .army_frontage_audit(source)
            .is_none_or(|a| a.status != ArmyFrontageStatus::Complete)
        {
            return Err(GEOMETRY);
        }
        if self
            .army_critical_windows(&affected)
            .iter()
            .any(|(anchor, missing)| critical.get(anchor).is_none_or(|old| old < missing))
        {
            return Err(
                "This change would worsen a critical gap. Reinforce the affected sectors first.",
            );
        }
        self.command.army_pending.insert(source);
        self.refresh_operational_summaries();
        Ok(())
    }

    /// Split the nearest eligible flank. Physical windows that wrap around a
    /// bend stay together, and no other Corps receives a new boundary.
    fn split_army_sector(
        &self,
        d: &mut ArmyDelegation,
        corps: FormationId,
    ) -> Result<(), &'static str> {
        let anchor = self
            .operational_summary(corps)
            .and_then(|s| s.anchor)
            .ok_or("Assign Battalions to the incoming Corps first.")?;
        let (_, index, after, donor, groups) = d
            .scope_order
            .iter()
            .enumerate()
            .filter_map(|(index, &donor)| {
                let edges = d.scopes.get(&donor)?;
                let groups = army_frontage_groups(edges);
                if groups.len() < 2 {
                    return None;
                }
                let first = anchor.distance_to(edges.first()?.friendly());
                let last = anchor.distance_to(edges.last()?.friendly());
                Some((first.min(last), index, last < first, donor, groups))
            })
            .min_by_key(|(distance, index, ..)| (*distance, *index))
            .ok_or("The front has no sector wide enough to split. Use a wider Army front.")?;
        let children = if after {
            [donor, corps]
        } else {
            [corps, donor]
        };
        let ranges = self
            .army_scope_ranges(&children, groups.len(), 1)
            .map_err(|_| GEOMETRY)?;
        for (id, range) in children.into_iter().zip(ranges) {
            d.scopes
                .insert(id, groups[range].iter().flatten().copied().collect());
        }
        d.scope_order.insert(index + usize::from(after), corps);
        Ok(())
    }

    /// Keep distant boundaries intact. One immediate neighbour absorbs the
    /// sector if possible, otherwise split the vacated windows between both.
    fn merge_army_sector(
        &self,
        d: &mut ArmyDelegation,
        corps: FormationId,
    ) -> Result<(), &'static str> {
        if d.scope_order.len() < 2 {
            return Err("Admit a replacement Corps before releasing the last sector.");
        }
        let i = d
            .scope_order
            .iter()
            .position(|&id| id == corps)
            .ok_or(GEOMETRY)?;
        let edges = d.scopes.remove(&corps).ok_or(GEOMETRY)?;
        let groups = army_frontage_groups(&edges);
        let left = i.checked_sub(1).and_then(|n| d.scope_order.get(n)).copied();
        let right = d.scope_order.get(i + 1).copied();
        let spare = |id: Option<FormationId>| {
            id.and_then(|id| {
                let occupied = d
                    .scopes
                    .get(&id)?
                    .iter()
                    .map(|e| e.friendly())
                    .collect::<BTreeSet<_>>()
                    .len();
                Some(
                    self.operational_summary(id)?
                        .line_units
                        .saturating_sub(occupied),
                )
            })
            .unwrap_or(0)
        };
        let (a, b) = (spare(left), spare(right));
        let split = if a >= groups.len() && a >= b {
            groups.len()
        } else if b >= groups.len() {
            0
        } else if a + b >= groups.len() {
            army_weighted_ranges(&[a as u64, b as u64], groups.len(), 1)
                .map_err(|_| CAPACITY)?
                .first()
                .ok_or(CAPACITY)?
                .end
        } else {
            return Err(CAPACITY);
        };
        if let Some(id) = left {
            d.scopes
                .get_mut(&id)
                .ok_or(GEOMETRY)?
                .extend(groups[..split].iter().flatten().copied());
        }
        if let Some(id) = right {
            d.scopes
                .get_mut(&id)
                .ok_or(GEOMETRY)?
                .splice(..0, groups[split..].iter().flatten().copied());
        }
        d.scope_order.remove(i);
        Ok(())
    }

    /// Keep stable IDs and policy choices on surviving lanes. New lanes inherit
    /// the Army policy, and only a planned objective can be repartitioned.
    pub(super) fn partition_planned_objective(
        &mut self,
        d: &ArmyDelegation,
    ) -> Result<BTreeMap<FormationId, OffensivePlanId>, Rejection> {
        let parent = d
            .offensive
            .and_then(|id| self.offensive_plan(id))
            .ok_or(Rejection::InvalidHierarchy)?;
        let cells = parent.objective_cells.clone();
        let faction = parent.faction;
        let policy = |plan: &crate::OffensivePlan| {
            (
                plan.execution.posture,
                plan.execution.reserve_policy,
                plan.execution.exploitation_policy,
                plan.enemy_handling,
            )
        };
        let inherited = policy(parent);
        let ranges = self.army_delegated_ranges(d, cells.len(), 2)?;
        let mut objectives = BTreeMap::new();
        for (&child, range) in d.scope_order.iter().zip(ranges) {
            let lane = &cells[range];
            let (id, settings) = if let Some(&id) = d.child_objectives.get(&child) {
                let existing = self.offensive_plan(id).ok_or(Rejection::InvalidHierarchy)?;
                let settings = policy(existing);
                if existing.objective_cells != lane
                    && !matches!(
                        self.edit_offensive_plan(faction, id, lane),
                        OffensiveResult::Edited(_)
                    )
                {
                    return Err(Rejection::ChildOperationRejected);
                }
                (id, settings)
            } else {
                let source = *d.children.get(&child).ok_or(Rejection::InvalidHierarchy)?;
                let OffensiveResult::Created(id) =
                    self.create_offensive_plan(faction, source, lane)
                else {
                    return Err(Rejection::ChildOperationRejected);
                };
                (id, inherited)
            };
            let plan = self
                .offensive
                .records
                .get_mut(&id)
                .ok_or(Rejection::InvalidHierarchy)?;
            plan.execution.posture = settings.0;
            plan.execution.reserve_policy = settings.1;
            plan.execution.exploitation_policy = settings.2;
            plan.enemy_handling = settings.3;
            objectives.insert(child, id);
        }
        Ok(objectives)
    }
}
