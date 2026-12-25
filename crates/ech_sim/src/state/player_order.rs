//! Direct unit orders, independent of formation plans and command hierarchy.
use super::*;

/// Approach from the selected cohort's queue origins to the click. Unnormalised
/// axial dot and cross products avoid rounding an axis on a hex boundary.
pub(super) struct Approach {
    target: MicroHexCoord,
    q: i128,
    r: i128,
}

impl Approach {
    pub(super) fn new(target: MicroHexCoord) -> Self {
        Self { target, q: 0, r: 0 }
    }

    fn offset(&self, cell: MicroHexCoord) -> (i128, i128) {
        (
            i128::from(cell.q()) - i128::from(self.target.q()),
            i128::from(cell.r()) - i128::from(self.target.r()),
        )
    }

    pub(super) fn include(&mut self, origin: MicroHexCoord) {
        let (q, r) = self.offset(origin);
        self.q -= q;
        self.r -= r;
    }

    /// Prefer a compact line on the near side, keeping each wing on its
    /// original side of the advance. HQs stay behind the manoeuvre units.
    pub(super) fn rank(
        &self,
        origin: MicroHexCoord,
        hq: bool,
        slot: &GroupDestinationSlot,
    ) -> (bool, u64, bool, i128) {
        let (q, r) = self.offset(slot.coordinate);
        let (from_q, from_r) = self.offset(origin);
        let depth = (2 * self.q + self.r) * q + (2 * self.r + self.q) * r;
        let flank = (self.q * r - self.r * q).signum();
        let from_flank = (self.q * from_r - self.r * from_q).signum();
        if hq {
            (depth >= 0, slot.ring, false, depth)
        } else {
            (depth > 0, slot.ring, flank * from_flank < 0, depth.abs())
        }
    }
}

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
        if friendly {
            CommandResult::GroupAreaMove(result)
        } else {
            CommandResult::GroupAreaAdvance(result)
        }
    }

    /// Use the published admission, never the submitted selection. In particular,
    /// defenders and rejected attackers do not acquire a player hold.
    pub(super) fn retain_player_orders(&mut self, result: &CommandResult) {
        use DestinationIntentCancellationReason::{ReplacedByAttack, ReplacedByMovement};
        match result {
            CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. } => {
                self.retain_player_order(*unit_id, Some(ReplacedByMovement));
            }
            CommandResult::GroupAreaMove(group) | CommandResult::GroupAreaAdvance(group) => {
                let replaced =
                    matches!(result, CommandResult::GroupAreaMove(_)).then_some(ReplacedByMovement);
                for assignment in &group.assigned {
                    self.retain_player_order(assignment.unit_id, replaced);
                }
            }
            CommandResult::AttackOrder(attack) => {
                for id in attack.accepted_attackers() {
                    self.retain_player_order(id, Some(ReplacedByAttack));
                }
            }
            _ => {}
        }
    }

    pub(super) fn retain_player_order(
        &mut self,
        id: UnitId,
        replacement: Option<DestinationIntentCancellationReason>,
    ) {
        // Supersede only a previous manual failure. Preserve offensive latches,
        // live waypoint queues and the outcome of a new contact attempt.
        if let Some(reason) = replacement
            && let Some(intent) = self.destination_intents.get_mut(&id)
            && matches!(
                intent.source(),
                DestinationIntentSource::Direct | DestinationIntentSource::GroupArea
            )
            && matches!(intent.status(), DestinationIntentStatus::Failed { .. })
        {
            intent.cancel(reason);
        }
        if self.player_orders.insert(id) {
            self.player_control_changed(id);
        }
    }

    /// A paused/resumed order cannot own another executor's live work.
    /// Read records directly because load validation precedes index reconstruction.
    pub(super) fn player_control_valid(&self, id: UnitId) -> bool {
        self.unit(id).is_some_and(Unit::is_on_map)
            && self.relocation_owner(id).is_none()
            && self.order(id).is_none_or(|order| {
                !order.status().is_active()
                    || matches!(
                        order.source(),
                        MovementPlanSource::Direct | MovementPlanSource::GroupArea
                    )
            })
            && self.destination_intent(id).is_none_or(|intent| {
                !intent.status().is_active()
                    || matches!(
                        intent.source(),
                        DestinationIntentSource::Direct | DestinationIntentSource::GroupArea
                    )
            })
    }

    pub(super) fn resume_plan(&mut self, ids: &[UnitId]) -> CommandResult {
        let mut unit_ids = Vec::new();
        for id in ids.iter().copied().collect::<BTreeSet<_>>() {
            if !self.has_player_order(id) || !self.player_control_valid(id) {
                continue;
            }
            self.player_orders.remove(&id);
            self.transport.clear(id);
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
        self.wake_specialist_observers(unit);
        if self.artillery.records.get(&unit).is_some_and(|record| {
            record.policy == crate::FireSupportPolicy::Automatic && record.combat.is_some()
        }) && self.has_player_order(unit)
        {
            self.artillery_recovery(unit);
        }
        // A hold may change without a route revision. Invalidate just its controller.
        if let Some(id) = self.offensive.controllers.get(&unit)
            && let Some(plan) = self.offensive.records.get_mut(id)
        {
            plan.execution.last_inputs = None;
            plan.execution.reserves.last_inputs = None;
        }
        self.mark_assigned_front_line_pending(unit);
        // A designated reserve may stage without an assigned frontline.
        self.note_command_unit_changes(&[unit]);
        if let Some(source) = self.front_line_assignment_by_unit.get(&unit).copied() {
            self.wake_defensive_source(source);
        }
    }
}
