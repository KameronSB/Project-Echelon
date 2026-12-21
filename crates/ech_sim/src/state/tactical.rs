//! Lower formation point orders reuse the admitted offensive roster, fixed
//! lanes, local planner, safety assignments and reserve lifecycle.
use super::*;
use crate::{FrontLineObjectiveRules as Rules, OffensiveParticipant, OffensivePlan};
use serde::{Deserialize, Serialize};

/// A reviewed local advance can concentrate combat power or distribute it across
/// related approach edges. Auto resolves once at admission.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum TacticalAdvanceMode {
    #[default]
    Auto,
    Broad,
    Concentrated,
}

#[derive(Clone)]
struct TacticalLane {
    edge_index: usize,
    anchor: MicroHexCoord,
    target: MicroHexCoord,
    cells: BTreeSet<MicroHexCoord>,
    travel: u64,
    enemy: u64,
}

/// Future staff inputs, expressed as signed adjustments to the neutral
/// command. V1 grants no extra information, actions, power or movement.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TacticalCapability {
    pub commander_experience: i16,
    pub staff_quality: i16,
    pub initiative: i16,
    pub caution: i16,
    pub communications: i16,
}

impl GameState {
    /// Eligibility alone grants no authority. Only reviewed order admission
    /// installs the groupings below. No commander progression is simulated.
    pub fn tactical_capability(&self, id: FormationId) -> Option<TacticalCapability> {
        let command = self.oob.formation(id)?;
        (command.is_active()
            && command.capabilities().is_independently_commandable()
            && command.capabilities().can_execute_operations()
            && matches!(
                command.kind(),
                FormationKind::Regiment | FormationKind::Brigade | FormationKind::Division
            ))
        .then(TacticalCapability::default)
    }

    /// Read the retained admission policy, including after loading a save.
    pub fn is_tactical_point(&self, id: crate::OffensivePlanId) -> bool {
        self.offensive_plan(id).is_some_and(|plan| {
            self.objective_for_source(plan.source).is_some_and(|o| {
                matches!(
                    o.policy_version,
                    crate::FrontLineObjectiveRules::TACTICAL_VERSION
                        | crate::FrontLineObjectiveRules::TACTICAL_REVIEW_VERSION
                        | Rules::TACTICAL_CONCENTRATED_VERSION
                        | Rules::TACTICAL_BROAD_VERSION
                ) && o.offensive_plan == Some(id)
                    && o.execution_owner == plan.owner
                    && o.phase != crate::FrontLineObjectivePhase::Cleared
            })
        })
    }

    pub(super) fn tactical_admission(&self, plan: &OffensivePlan) -> bool {
        if let Some(owner) = self.tactical_advance_owner(plan.id) {
            return self.oob.formation(owner).is_some_and(|record| {
                matches!(
                    record.kind(),
                    FormationKind::Regiment | FormationKind::Brigade | FormationKind::Division
                )
            }) && plan.objective_cells.len() == 1
                && plan.participant_scope.is_none();
        }
        plan.objective_cells.len() == 1 && plan.participant_scope.is_none()
            && self.tactical_capability(plan.owner).is_some()
            // Never replace explicit subordinate sectors with inferred groups.
            && self.front_line_order(plan.source).is_some_and(|line| line.participating_formations().is_empty())
            && self.committed_frontage_topology(plan.source).is_some_and(|t| t.sectors.is_empty())
    }

    /// Freeze the current operational chain, including the host of each loan.
    /// Going via the effective parent of each admitted leaf avoids resurveying
    /// all descendants for every Battalion. Direct loans work with their host.
    fn tactical_branch(&self, owner: FormationId, unit: UnitId) -> FormationId {
        self.oob
            .battalion_formation_for_unit(unit)
            .and_then(|leaf| self.oob.effective_parent(leaf.id(), self.clock.elapsed()))
            .filter(|parent| {
                matches!(
                    parent.kind(),
                    FormationKind::Regiment | FormationKind::Brigade | FormationKind::AdHocGroup
                )
            })
            .map_or(owner, FormationRecord::id)
    }

    /// Run once on the unpublished command candidate, before the first tick.
    /// The source anchor and target remain immutable. Save the shared local
    /// shoulder in the existing lane so normal dirty notifications, input
    /// equality, secondary exclusions and save/replay all see the same cells.
    pub(super) fn stage_tactical_point(
        &self,
        plan: &OffensivePlan,
        participants: &mut [OffensiveParticipant],
    ) {
        if !self.tactical_admission(plan) {
            return;
        }
        let Some(target) = plan.objective_cells.first().copied() else {
            return;
        };
        let excluded = self.secondary_frontage_contact_cells(plan.source);
        let mut shoulders = BTreeMap::<MicroHexCoord, Vec<MicroHexCoord>>::new();
        for p in participants {
            p.responsibility = self.tactical_branch(
                self.tactical_advance_owner(plan.id).unwrap_or(plan.owner),
                p.unit_id,
            );
            let anchor = p.source_anchor;
            // At most six additional approach cells at the primary. Never
            // project a second hostile axis into an unrelated contact.
            let shoulder = shoulders.entry(anchor).or_insert_with(|| {
                anchor
                    .checked_neighbours()
                    .into_iter()
                    .flatten()
                    .filter(|&c| {
                        !excluded.contains(&c)
                            && c.distance_to(target) <= crate::FrontLineObjectiveRules::LOCAL_RADIUS
                            && self.coverage_friendly_cell(plan.faction, c)
                            && self.map.get(c).is_some_and(|tile| tile.is_traversable())
                    })
                    .collect()
            });
            p.lane.extend(shoulder.iter().copied());
        }
    }

    /// The resolved V1.2 mode is read from the retained objective policy.
    #[must_use]
    pub fn tactical_advance_mode(&self, id: crate::OffensivePlanId) -> Option<TacticalAdvanceMode> {
        let objective = self.objective_for_source(self.offensive_plan(id)?.source)?;
        if objective.offensive_plan != Some(id) {
            return None;
        }
        match objective.policy_version {
            Rules::TACTICAL_BROAD_VERSION => Some(TacticalAdvanceMode::Broad),
            Rules::TACTICAL_CONCENTRATED_VERSION => Some(TacticalAdvanceMode::Concentrated),
            _ => None,
        }
    }

    /// Search the short directed corridor beyond one actual primary contact.
    /// A lane may bend around terrain, but cannot cross another friendly contact,
    /// a secondary component, or extend outside the local point-order radius.
    fn tactical_lane(
        &self,
        faction: FactionId,
        unit: UnitId,
        edge_index: usize,
        edge: FrontLineEdge,
        target: MicroHexCoord,
        excluded: &BTreeSet<MicroHexCoord>,
    ) -> Option<TacticalLane> {
        let anchor = edge.friendly();
        let start = edge.opposing();
        let depth = anchor.distance_to(target);
        if depth == 0
            || depth > Rules::LOCAL_RADIUS
            || excluded.contains(&start)
            || excluded.contains(&target)
            || self.coverage_friendly_cell(faction, start)
            || self.coverage_friendly_cell(faction, target)
        {
            return None;
        }
        let first = self
            .adjacent_travel_cost(unit, anchor, start)?
            .total
            .value();
        let mut open = BTreeSet::from([(first, 1_u64, start)]);
        let mut best = BTreeMap::from([((start, 1_u64), first)]);
        let mut previous = BTreeMap::from([((start, 1_u64), anchor)]);
        while let Some((cost, steps, cell)) = open.pop_first() {
            if best.get(&(cell, steps)) != Some(&cost) {
                continue;
            }
            if cell == target {
                let mut cells = BTreeSet::from([anchor, cell]);
                let mut current = cell;
                let mut depth = steps;
                while depth > 0 {
                    current = *previous.get(&(current, depth))?;
                    cells.insert(current);
                    depth -= 1;
                }
                let enemy = cells
                    .iter()
                    .map(|&c| u64::from(self.estimate_enemy_strength(faction, c).defence_power))
                    .sum();
                return Some(TacticalLane {
                    edge_index,
                    anchor,
                    target,
                    cells,
                    travel: cost,
                    enemy,
                });
            }
            if steps >= Rules::LOCAL_RADIUS {
                continue;
            }
            for next in cell.checked_neighbours().into_iter().flatten() {
                if next == anchor
                    || next.distance_to(anchor) > Rules::LOCAL_RADIUS
                    || steps + 1 + next.distance_to(target) > Rules::LOCAL_RADIUS
                    || excluded.contains(&next)
                    || self.coverage_friendly_cell(faction, next)
                {
                    continue;
                }
                let Some(edge_cost) = self.adjacent_travel_cost(unit, cell, next) else {
                    continue;
                };
                let value = cost.saturating_add(edge_cost.total.value());
                let next_depth = steps + 1;
                if best.get(&(next, next_depth)).is_none_or(|old| value < *old) {
                    best.insert((next, next_depth), value);
                    previous.insert((next, next_depth), cell);
                    open.insert((value, next_depth, next));
                }
            }
        }
        None
    }

    /// Choose at most one related contact on each side of the centre lane.
    /// The effective contact order defines the sides. Broad lanes finish at
    /// neighbouring points at comparable depth; penetration shoulders finish
    /// shallower and maintain their connection to the established front.
    fn tactical_side_lanes(
        &self,
        plan: &OffensivePlan,
        edges: &[(usize, FrontLineEdge)],
        center: &TacticalLane,
        unit: UnitId,
        excluded: &BTreeSet<MicroHexCoord>,
        broad: bool,
    ) -> Vec<TacticalLane> {
        let mut choices = Vec::new();
        let depth = center.anchor.distance_to(center.target);
        for left in [true, false] {
            let mut candidates = Vec::new();
            for &(index, edge) in edges {
                if (index < center.edge_index) != left
                    || index == center.edge_index
                    || edge.friendly() == center.anchor
                    || index.abs_diff(center.edge_index) > 6
                {
                    continue;
                }
                let goals = center
                    .target
                    .checked_neighbours()
                    .into_iter()
                    .flatten()
                    .chain([edge.opposing()]);
                for goal in goals {
                    if goal == center.target
                        || choices
                            .iter()
                            .any(|lane: &TacticalLane| lane.target == goal)
                        || goal.distance_to(center.target) > 2
                    {
                        continue;
                    }
                    let local_depth = edge.friendly().distance_to(goal);
                    if broad {
                        if local_depth.abs_diff(depth) > 1 || goal.distance_to(center.target) > 1 {
                            continue;
                        }
                    } else if local_depth >= depth && depth > 1 {
                        continue;
                    }
                    let Some(lane) =
                        self.tactical_lane(plan.faction, unit, index, edge, goal, excluded)
                    else {
                        continue;
                    };
                    // Two related objectives must have distinct hostile entries,
                    // and cannot converge through the centre's hostile corridor.
                    if lane
                        .cells
                        .iter()
                        .any(|cell| *cell != lane.anchor && center.cells.contains(cell))
                    {
                        continue;
                    }
                    candidates.push(lane);
                }
            }
            candidates.sort_by_key(|lane| {
                (
                    lane.anchor.distance_to(center.anchor),
                    lane.target.distance_to(center.target),
                    lane.enemy,
                    lane.travel,
                    lane.edge_index,
                    lane.target,
                )
            });
            if let Some(lane) = candidates.into_iter().find(|candidate| {
                choices.iter().all(|other: &TacticalLane| {
                    !candidate
                        .cells
                        .iter()
                        .any(|cell| *cell != candidate.anchor && other.cells.contains(cell))
                })
            }) {
                choices.push(lane);
            }
        }
        choices
    }

    /// Admission alone sets the participating branches and terminal lanes.
    /// Ordinary offensive execution retains all movement, capture, combat,
    /// supply, safety and recovery authority. No planner persists a second
    /// roster or performs a new map-wide search at each tick.
    pub(super) fn configure_tactical_advance(
        &mut self,
        id: crate::OffensivePlanId,
        selected: FormationId,
        requested: TacticalAdvanceMode,
    ) -> bool {
        let Some(plan) = self.offensive_plan(id).cloned() else {
            return false;
        };
        let Some(&target) = plan.objective_cells.first() else {
            return false;
        };
        let Some(positions) = self.tactical_advance_positions(id) else {
            return false;
        };
        let Some(primary) = self
            .committed_frontage_topology(plan.source)
            .and_then(|t| t.primary_component())
        else {
            return false;
        };
        let Some(unit) = plan.execution.participants.first().map(|p| p.unit_id) else {
            return false;
        };
        let excluded = self.secondary_frontage_contact_cells(plan.source);
        let edges = primary
            .edges
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, edge)| {
                positions.contains(&edge.friendly())
                    && edge.friendly().distance_to(target) <= Rules::LOCAL_RADIUS
            })
            .collect::<Vec<_>>();
        let Some(center) = edges
            .iter()
            .filter_map(|&(index, edge)| {
                self.tactical_lane(plan.faction, unit, index, edge, target, &excluded)
            })
            .min_by_key(|lane| {
                (
                    lane.anchor.distance_to(target),
                    lane.enemy,
                    lane.travel,
                    lane.edge_index,
                )
            })
        else {
            return false;
        };
        let mut execution = plan.execution.clone();
        let count = execution.participants.len();
        let physical = self.physical_frontage_observation(plan.source);
        let mut primaries = physical
            .iter()
            .flat_map(|o| &o.positions)
            .filter_map(|p| p.primary)
            .collect::<BTreeSet<_>>();
        let actual_primaries = execution
            .participants
            .iter()
            .filter(|p| primaries.contains(&p.unit_id))
            .count();
        // A newly drawn front may not yet have physically arrived. Avoid
        // assigning its likely first holder as the sole advancing element.
        let occupied = physical
            .into_iter()
            .flat_map(|o| o.positions)
            .filter(|p| p.primary.is_some())
            .map(|p| p.coordinate)
            .collect::<BTreeSet<_>>();
        let mut projected = BTreeMap::new();
        if let Some(line) = self.front_line_order(plan.source) {
            for a in line.deployment().assignments() {
                if !occupied.contains(&a.target())
                    && self
                        .unit(a.unit_id())
                        .is_some_and(Unit::is_organised_combat_unit)
                {
                    projected
                        .entry(a.target())
                        .and_modify(|id: &mut UnitId| *id = (*id).min(a.unit_id()))
                        .or_insert(a.unit_id());
                }
            }
        }
        primaries.extend(projected.into_values());
        let potential = execution
            .participants
            .iter()
            .filter(|p| {
                !primaries.contains(&p.unit_id)
                    && self.offensive_ready(p.unit_id, execution.posture)
            })
            .count();
        // A broad order needs at least two potential lead elements and enough
        // other strength for frontage and reserve. Resistance biases Auto to
        // concentration; the actual local attack estimator still gates combat.
        let mut mode = requested;
        let mut broad_lanes = if count >= 4 && potential >= 2 {
            self.tactical_side_lanes(&plan, &edges, &center, unit, &excluded, true)
        } else {
            Vec::new()
        };
        if mode == TacticalAdvanceMode::Auto {
            broad_lanes
                .retain(|lane| lane.enemy == 0 && lane.travel <= center.travel.saturating_mul(2));
            mode = if count >= 6
                && potential >= 3
                && actual_primaries >= 2
                && center.enemy == 0
                && !broad_lanes.is_empty()
            {
                TacticalAdvanceMode::Broad
            } else {
                TacticalAdvanceMode::Concentrated
            };
        }
        let mut lanes = vec![center];
        match mode {
            TacticalAdvanceMode::Broad => {
                if broad_lanes.is_empty() {
                    return false;
                }
                let side_limit = if requested == TacticalAdvanceMode::Auto || potential < 5 {
                    1
                } else {
                    2
                };
                lanes.extend(
                    broad_lanes
                        .into_iter()
                        .take(potential.saturating_sub(1).min(side_limit)),
                );
            }
            TacticalAdvanceMode::Concentrated => {
                if count >= 6
                    && potential >= 3
                    && lanes[0].anchor.distance_to(target) > 1
                    && (requested == TacticalAdvanceMode::Concentrated
                        || (lanes[0].enemy == 0 && actual_primaries >= 2))
                {
                    let support =
                        self.tactical_side_lanes(&plan, &edges, &lanes[0], unit, &excluded, false);
                    // Leave another element available for the tip beside the
                    // shoulders and preserve the normal reserve selection.
                    lanes.extend(support.into_iter().take(potential.saturating_sub(2)));
                }
            }
            TacticalAdvanceMode::Auto => return false,
        }
        for p in &mut execution.participants {
            p.responsibility = self.tactical_branch(selected, p.unit_id);
        }
        // With a single terminal, the original per-anchor approaches already
        // allow adjacent attackers from several directions. Preserve these
        // lanes, reserve policy and branch priority when no lateral task is
        // deliberately assigned.
        if lanes.len() == 1 {
            return self.stamp_tactical_advance(&plan, execution, mode);
        }
        let mut assignment = vec![None; count];
        let mut leads = Vec::new();
        for (axis, lane) in lanes.iter().enumerate() {
            let candidate = execution
                .participants
                .iter()
                .enumerate()
                .filter(|(index, _)| assignment[*index].is_none())
                .min_by_key(|(_, p)| {
                    (
                        primaries.contains(&p.unit_id),
                        !self.offensive_ready(p.unit_id, execution.posture),
                        leads.contains(&p.responsibility),
                        p.source_anchor.distance_to(lane.anchor),
                        self.unit(p.unit_id)
                            .map_or(u64::MAX, |u| u.position().distance_to(lane.anchor)),
                        p.unit_id,
                    )
                });
            let Some((index, p)) = candidate else {
                return false;
            };
            assignment[index] = Some(axis);
            leads.push(p.responsibility);
        }
        let mut sizes = vec![1; lanes.len()];
        if mode == TacticalAdvanceMode::Concentrated {
            // A shoulder deserves a backup. Its nominal first element may
            // remain on physical frontage, or become depleted while the main
            // effort is deploying. Leave at least two potential centre leads.
            let mut mobile = potential.saturating_sub(lanes.len());
            for axis in 1..lanes.len() {
                let candidate = execution
                    .participants
                    .iter()
                    .enumerate()
                    .filter(|(index, _)| assignment[*index].is_none())
                    .filter(|(_, p)| primaries.contains(&p.unit_id) || mobile > 1)
                    .min_by_key(|(_, p)| {
                        (
                            primaries.contains(&p.unit_id),
                            !self.offensive_ready(p.unit_id, execution.posture),
                            leads[axis] != p.responsibility,
                            p.source_anchor.distance_to(lanes[axis].anchor),
                            p.unit_id,
                        )
                    });
                if let Some((index, p)) = candidate {
                    assignment[index] = Some(axis);
                    sizes[axis] += 1;
                    if !primaries.contains(&p.unit_id) {
                        mobile = mobile.saturating_sub(1);
                    }
                }
            }
        }
        for (index, p) in execution.participants.iter().enumerate() {
            if assignment[index].is_some() {
                continue;
            }
            let axis = if mode == TacticalAdvanceMode::Concentrated {
                0
            } else {
                (0..lanes.len())
                    .min_by_key(|&axis| {
                        (
                            sizes[axis] >= count.div_ceil(lanes.len()),
                            leads[axis] != p.responsibility,
                            p.source_anchor.distance_to(lanes[axis].anchor),
                            sizes[axis],
                            axis,
                        )
                    })
                    .unwrap_or(0)
            };
            assignment[index] = Some(axis);
            sizes[axis] += 1;
        }
        // A common friendly approach joins each branch to its chosen entry.
        // Include only the bounded local cells, and keep the original friendly
        // deployment leg from the participant's current location.
        let friendly = target
            .checked_within_radius(Rules::LOCAL_RADIUS as u32)
            .into_iter()
            .flatten()
            .filter(|&cell| {
                !excluded.contains(&cell)
                    && self.coverage_friendly_cell(plan.faction, cell)
                    && self.map.get(cell).is_some_and(|t| t.is_traversable())
            })
            .collect::<BTreeSet<_>>();
        for (p, axis) in execution.participants.iter_mut().zip(assignment) {
            let lane = &lanes[axis.unwrap_or(0)];
            p.objectives = vec![lane.target];
            p.lane
                .retain(|cell| self.coverage_friendly_cell(plan.faction, *cell));
            p.lane.extend(friendly.iter().copied());
            p.lane.extend(lane.cells.iter().copied());
            p.lane.insert(p.source_anchor);
        }
        self.stamp_tactical_advance(&plan, execution, mode)
    }

    fn stamp_tactical_advance(
        &mut self,
        plan: &OffensivePlan,
        mut execution: crate::OffensiveExecution,
        mode: TacticalAdvanceMode,
    ) -> bool {
        execution.last_inputs = None;
        let Some(source) = self.objective_for_source(plan.source).map(|o| o.source) else {
            return false;
        };
        let Some(objective) = self.frontline_objectives.records.get_mut(&source) else {
            return false;
        };
        objective.policy_version = match mode {
            TacticalAdvanceMode::Broad => Rules::TACTICAL_BROAD_VERSION,
            _ => Rules::TACTICAL_CONCENTRATED_VERSION,
        };
        self.store_offensive_execution(plan.id, execution);
        self.wake_offensive_source(plan.source);
        true
    }

    pub(super) fn cohesive_tactical_advance(&self, plan: &OffensivePlan) -> bool {
        self.tactical_advance_mode(plan.id).is_some()
            && plan
                .execution
                .participants
                .iter()
                .filter_map(|p| p.objectives.last())
                .any(|target| Some(target) != plan.objective_cells.last())
    }

    /// A lane is held only by an eligible admitted Battalion at its terminal
    /// cell. Friendly colour alone cannot complete an advance or secure a flank.
    pub(super) fn tactical_held_targets(&self, plan: &OffensivePlan) -> BTreeSet<MicroHexCoord> {
        let Some(objective) = self.point_objective_for_plan(plan.id) else {
            return BTreeSet::new();
        };
        let participants = plan
            .execution
            .participants
            .iter()
            .filter(|p| {
                !matches!(
                    p.status,
                    crate::OffensiveParticipantStatus::Removed
                        | crate::OffensiveParticipantStatus::Failed
                ) && !objective.released.contains(&p.unit_id)
            })
            .map(|p| p.unit_id)
            .collect::<BTreeSet<_>>();
        plan.execution
            .participants
            .iter()
            .filter_map(|p| p.objectives.last().copied())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|&target| {
                let observation = self.observe_objective_cell(plan.faction, target);
                observation.is_held()
                    && observation
                        .eligible_holders
                        .iter()
                        .any(|id| participants.contains(id))
            })
            .collect()
    }

    /// An accepted shoulder is never silently removed on assignment expiry.
    /// Report an unstaffed terminal so the player can review a fresh order
    /// with the current roster. Temporary unreadiness and recoverable contact
    /// remain under the ordinary recovery policy.
    pub(super) fn tactical_unstaffed_lane(&self, plan: &OffensivePlan) -> bool {
        if !self.cohesive_tactical_advance(plan) {
            return false;
        }
        let Some(objective) = self.point_objective_for_plan(plan.id) else {
            return false;
        };
        let held = self.tactical_held_targets(plan);
        let available = plan
            .execution
            .participants
            .iter()
            .filter(|p| {
                p.status != crate::OffensiveParticipantStatus::Removed
                    && !objective.released.contains(&p.unit_id)
            })
            .filter_map(|p| p.objectives.last())
            .collect::<BTreeSet<_>>();
        plan.execution
            .participants
            .iter()
            .filter_map(|p| p.objectives.last())
            .any(|target| !held.contains(target) && !available.contains(target))
    }

    pub(super) fn tactical_advance_complete(&self, plan: &OffensivePlan) -> bool {
        let held = self.tactical_held_targets(plan);
        plan.objective_cells
            .iter()
            .all(|target| held.contains(target))
            && plan
                .execution
                .participants
                .iter()
                .filter_map(|p| p.objectives.last())
                .all(|target| held.contains(target))
    }

    /// For a penetration, a nearby retained shoulder has to be physically
    /// secured before the tip pushes more than one hex beyond its source.
    pub(super) fn tactical_step_supported(
        &self,
        plan: &OffensivePlan,
        participant: &OffensiveParticipant,
        target: MicroHexCoord,
        held: &BTreeSet<MicroHexCoord>,
    ) -> bool {
        if self.tactical_advance_mode(plan.id) != Some(TacticalAdvanceMode::Concentrated)
            || participant.objectives.last() != plan.objective_cells.last()
            || target.distance_to(participant.source_anchor) <= 1
            || self.coverage_friendly_cell(plan.faction, target)
        {
            return true;
        }
        plan.execution
            .participants
            .iter()
            .filter_map(|p| p.objectives.last())
            .all(|shoulder| {
                Some(shoulder) == plan.objective_cells.last()
                    || shoulder.distance_to(target) > 1
                    || held.contains(shoulder)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ech_core::{Elevation, MicroHexMap, MicroHexTile, TerrainClass};

    #[test]
    fn directed_tactical_lane_bends_around_terrain_within_local_radius() {
        let anchor = MicroHexCoord::new(-2, -1);
        let contact = MicroHexCoord::new(-1, -1);
        let blocked = MicroHexCoord::new(0, -1);
        let goal = MicroHexCoord::new(1, -1);
        let mut map = MicroHexMap::new();
        for q in -3..=2 {
            for r in -3..=1 {
                let cell = MicroHexCoord::new(q, r);
                map.insert(MicroHexTile::new(
                    cell,
                    TerrainClass::Plains,
                    Elevation::new(0),
                    cell != blocked,
                ))
                .unwrap();
            }
        }
        let mut state = GameState::new(map);
        let unit = UnitId::new(1);
        state
            .insert_unit(Unit::new(
                unit,
                FactionId::SideA,
                "Lane test",
                anchor,
                MovementProfile::ProvisionalGround,
            ))
            .unwrap();
        state
            .set_control(anchor, TerritorialControl::Controlled(FactionId::SideA))
            .unwrap();
        let edge = FrontLineEdge::new(anchor, contact, HexDirection::East);
        let lane = state
            .tactical_lane(FactionId::SideA, unit, 0, edge, goal, &BTreeSet::new())
            .unwrap();
        assert_eq!(lane.cells.len(), 5);
        assert!(lane.cells.contains(&anchor));
        assert!(lane.cells.contains(&contact));
        assert!(lane.cells.contains(&goal));
        assert!(!lane.cells.contains(&blocked));
        assert!(
            state
                .tactical_lane(
                    FactionId::SideA,
                    unit,
                    0,
                    edge,
                    goal,
                    &BTreeSet::from([contact])
                )
                .is_none()
        );
    }
}
