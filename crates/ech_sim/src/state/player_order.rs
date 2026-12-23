//! Direct unit orders, independent of formation plans and command hierarchy.
use super::*;

impl GameState {
    /// Live operational snapshot including physically owned HQs, never shared hosts.
    #[must_use]
    pub fn player_order_units(&self, formation: FormationId) -> Vec<UnitId> {
        let mut ids = BTreeSet::new();
        let mut stack = vec![formation];
        while let Some(id) = stack.pop() {
            let Some(record) = self.oob.formation(id).filter(|record| record.is_active()) else {
                continue;
            };
            ids.extend(
                record
                    .unit()
                    .into_iter()
                    .chain(record.hq_unit())
                    .filter(|id| self.unit(*id).is_some_and(Unit::is_on_map)),
            );
            stack.extend(
                self.oob
                    .effective_children(id, self.clock.elapsed())
                    .into_iter()
                    .map(FormationRecord::id),
            );
        }
        ids.into_iter().collect()
    }

    /// Includes the stationary hold after finishing or failing the queue.
    #[must_use]
    pub fn has_player_order(&self, unit: UnitId) -> bool {
        self.player_orders.contains(&unit)
    }

    pub(super) fn player_order(
        &mut self,
        ids: &[UnitId],
        target: MicroHexCoord,
        append: bool,
    ) -> CommandResult {
        let friendly = ids
            .iter()
            .find_map(|id| self.unit(*id))
            .is_some_and(|unit| {
                self.control_at(target) == Some(TerritorialControl::Controlled(unit.faction()))
            });
        let kind = if friendly {
            GroupOrderKind::PlayerMarch
        } else {
            GroupOrderKind::PlayerAdvance
        };
        let result = self.allocate_group_order(ids, target, append, kind, true);
        for assignment in &result.assigned {
            if self.player_orders.insert(assignment.unit_id) {
                self.player_control_changed(assignment.unit_id);
            }
        }
        if friendly {
            CommandResult::GroupAreaMove(result)
        } else {
            CommandResult::GroupAreaAdvance(result)
        }
    }

    pub(super) fn resume_plan(&mut self, ids: &[UnitId]) -> CommandResult {
        let mut unit_ids = Vec::new();
        for id in ids.iter().copied().collect::<BTreeSet<_>>() {
            if !self.player_orders.remove(&id) {
                continue;
            }
            // Release future waypoints, never withdraw participants from a live battle.
            if self.has_active_destination_intent(id)
                || self.active_movement_order_ids.contains(&id)
            {
                self.clear_movement_plan(id);
            }
            if let Some(formation) = self.oob.hq_formation_for_unit(id) {
                self.headquarters_manual_preferences.remove(&formation.id());
                self.pending_headquarters_positioning.insert(formation.id());
            }
            self.player_control_changed(id);
            unit_ids.push(id);
        }
        CommandResult::PlanResumed { unit_ids }
    }

    fn player_control_changed(&mut self, unit: UnitId) {
        // A hold may change without a route revision. Invalidate just its controller.
        if let Some(id) = self.offensive.controllers.get(&unit)
            && let Some(plan) = self.offensive.records.get_mut(id)
        {
            plan.execution.last_inputs = None;
            plan.execution.reserves.last_inputs = None;
        }
        self.mark_assigned_front_line_pending(unit);
        if let Some(source) = self.front_line_assignment_by_unit.get(&unit).copied() {
            self.wake_defensive_source(source);
            self.schedule_reserves_for_responsibility(source);
        }
    }
}
