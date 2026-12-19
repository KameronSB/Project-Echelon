//! Retained incrementally-reduced inputs that the operational summaries lack.
//! Keep them separate so no extra signal can wake an existing Army planner.
use super::*;
use crate::SupplyAccessReason;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ObservationIndex {
    membership: Option<u64>,
    cycle: u64,
    access: BTreeMap<UnitId, SupplyAccessReason>,
    handoff_revision: u64,
    pending: BTreeSet<FormationId>,
    pub(super) signals: BTreeMap<FormationId, CommandSignals>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct CommandSignals {
    pub(super) manoeuvre_units: usize,
    pub(super) available_power: u64,
    pub(super) manual_orders: usize,
    pub(super) in_combat: usize,
    organisation: u64,
    max_organisation: u64,
    consumers: usize,
    inaccessible: usize,
    unknown: usize,
    weighted_stock: u64,
    demand: u64,
    consumed: u64,
    refill: u64,
}

impl CommandSignals {
    fn material_change(self, old: Self) -> bool {
        use super::super::utility::{LOW_ORG, LOW_STOCK, RECOVERED_ORG, RECOVERED_STOCK};
        let band = |value: Option<u16>, low: u16, recovered: u16| {
            value.map(|v| (v / 1_000, v < low, v >= recovered))
        };
        self.manual_orders != old.manual_orders
            || self.in_combat != old.in_combat
            || self.manoeuvre_units != old.manoeuvre_units
            || self.available_power != old.available_power
            || self.unknown != old.unknown
            || self.inaccessible != old.inaccessible
            || band(self.organisation_bp(), LOW_ORG, RECOVERED_ORG)
                != band(old.organisation_bp(), LOW_ORG, RECOVERED_ORG)
            || band(
                self.supply(0).map(|s| s.stock_bp),
                LOW_STOCK,
                RECOVERED_STOCK,
            ) != band(
                old.supply(0).map(|s| s.stock_bp),
                LOW_STOCK,
                RECOVERED_STOCK,
            )
    }

    fn include(&mut self, child: &Self) {
        self.manoeuvre_units += child.manoeuvre_units;
        self.available_power += child.available_power;
        self.manual_orders += child.manual_orders;
        self.in_combat += child.in_combat;
        self.organisation += child.organisation;
        self.max_organisation += child.max_organisation;
        self.consumers += child.consumers;
        self.inaccessible += child.inaccessible;
        self.unknown += child.unknown;
        self.weighted_stock += child.weighted_stock;
        self.demand += child.demand;
        self.consumed += child.consumed;
        self.refill += child.refill;
    }

    pub(super) fn organisation_bp(self) -> Option<u16> {
        (self.organisation * 10_000)
            .checked_div(self.max_organisation)
            .map(|n| n.min(10_000) as u16)
    }

    pub(super) fn supply(self, completed_cycles: u64) -> Option<CommandSupplyAssessment> {
        let stock_bp = self.weighted_stock.checked_div(self.demand)?.min(10_000) as u16;
        Some(CommandSupplyAssessment {
            stock_bp,
            units: self.consumers,
            inaccessible: self.inaccessible,
            unknown_access: self.unknown,
            demand: self.demand,
            last_consumed: self.consumed,
            last_refill: self.refill,
            completed_cycles,
        })
    }
}

impl GameState {
    fn reduce_command_signals(&self, formation: FormationId) -> Option<CommandSignals> {
        let record = self.oob.formation(formation)?;
        let mut next = CommandSignals::default();
        let index = &self.intelligence.observations;
        // Own HQs consume once. A borrowed command host adds no physical unit.
        for id in [record.unit(), record.hq_unit()].into_iter().flatten() {
            let Some(unit) = self
                .unit(id)
                .filter(|u| u.is_on_map() && u.faction() == record.faction())
            else {
                continue;
            };
            if unit_represents_manoeuvre_strength(unit) {
                next.manoeuvre_units += 1;
                next.organisation += u64::from(unit.organisation().value());
                next.max_organisation += u64::from(unit.maximum_organisation().value());
                let manual = self.defensive_manual(id);
                let combat = self.engagement_for_unit(id).is_some();
                next.manual_orders += usize::from(manual);
                next.in_combat += usize::from(combat);
                if !manual && !combat && !self.coherent_reserve_holds(id) {
                    next.available_power += self.operational_summary(formation)?.ready_power;
                }
            }
            if let Some(status) = self.unit_supply_status(id) {
                let weight = u64::from(status.demand_per_cycle);
                next.consumers += 1;
                next.weighted_stock +=
                    u64::from(status.stock) * 10_000 / u64::from(status.capacity.max(1)) * weight;
                next.demand += weight;
                next.consumed += u64::from(status.last_consumed);
                next.refill += u64::from(status.last_refill);
                // Never consult the disposable access reason during a reduction.
                match index.access.get(&id) {
                    Some(SupplyAccessReason::Connected) => {}
                    Some(SupplyAccessReason::NoConnection | SupplyAccessReason::SourceDisabled) => {
                        next.inaccessible += 1
                    }
                    _ => next.unknown += 1,
                }
            }
        }
        if let Some(children) = self.command.children.get(&formation) {
            for id in children {
                next.include(index.signals.get(id)?);
            }
        }
        Some(next)
    }

    /// Only the end-tick hook may capture the completed supply field. Paused
    /// commands and post-load reads never resample a disposable connection.
    pub(crate) fn complete_intelligence_observations(&mut self, changed: &[UnitId]) {
        if self.intelligence.controllers.is_empty() {
            return;
        }
        let cycle = self.supply.completed_cycles();
        if self.intelligence.observations.membership.is_some()
            && self.intelligence.observations.cycle < cycle
        {
            // process_supply publishes every on-map consumer on a completed
            // distribution cycle. Load and paused commands never resample it.
            for &id in changed {
                if let Some(status) = self.unit_supply_status(id) {
                    self.intelligence
                        .observations
                        .access
                        .insert(id, status.reason);
                }
            }
        }
        self.intelligence.observations.cycle = cycle;
        self.refresh_intelligence_observations(changed);
    }

    /// No settled scans. Graph changes rebuild in deterministic depth order.
    pub(crate) fn refresh_intelligence_observations(&mut self, changed: &[UnitId]) {
        if self.intelligence.controllers.is_empty() {
            if self.intelligence.observations.membership.is_some() {
                self.intelligence.observations = ObservationIndex::default();
            }
            return;
        }
        let membership = Some(self.operational_membership_revision);
        let rebuild = self.intelligence.observations.membership != membership;
        if self.intelligence.observations.membership.is_none() {
            self.intelligence.observations.cycle = self.supply.completed_cycles();
        }
        if rebuild || self.handoff_revision() != self.intelligence.observations.handoff_revision {
            let affected = self.pending_intelligence_handoffs();
            let previous = std::mem::replace(&mut self.intelligence.observations.pending, affected);
            self.intelligence.observations.handoff_revision = self.handoff_revision();
            for id in previous
                .symmetric_difference(&self.intelligence.observations.pending)
                .copied()
                .collect::<Vec<_>>()
            {
                self.wake_commander(id);
            }
        }
        let mut pending = BTreeSet::new();
        let depth = |id: FormationId| {
            (
                Reverse(self.command.depths.get(&id).copied().unwrap_or(0)),
                id,
            )
        };
        if rebuild {
            self.intelligence.observations.membership = membership;
            self.intelligence.observations.signals.clear();
            pending.extend(self.command.depths.keys().copied().map(depth));
        } else {
            for &id in changed {
                if let Some(owner) = self
                    .command
                    .unit_formations
                    .get(&id)
                    .copied()
                    .or_else(|| self.oob.hq_formation_for_unit(id).map(FormationRecord::id))
                {
                    pending.insert(depth(owner));
                }
            }
        }
        while let Some((_, id)) = pending.pop_first() {
            let Some(next) = self.reduce_command_signals(id) else {
                continue;
            };
            let previous = self.intelligence.observations.signals.insert(id, next);
            if previous == Some(next) {
                continue;
            }
            if !rebuild
                && self.intelligence.controllers.contains_key(&id)
                && previous.is_none_or(|old| next.material_change(old))
            {
                self.wake_commander(id);
            }
            if !rebuild && let Some(&parent) = self.command.parents.get(&id) {
                pending.insert((
                    Reverse(self.command.depths.get(&parent).copied().unwrap_or(0)),
                    parent,
                ));
            }
        }
    }

    /// Waiting transfers protect the selected branch and both relevant commands,
    /// including a future receiver that is not yet an ancestor.
    fn pending_intelligence_handoffs(&self) -> BTreeSet<FormationId> {
        let mut affected = BTreeSet::new();
        for r in self.pending_handoffs() {
            let destination = match r.preview.action {
                crate::HandoffAction::ReportTo(id)
                | crate::HandoffAction::ReportAndJoin { superior: id, .. } => Some(id),
                crate::HandoffAction::Join(source) | crate::HandoffAction::Withdraw(source) => self
                    .front_line_order(source)
                    .map(FrontLineOrder::commanding_formation),
                _ => None,
            };
            for &root in &r.preview.formations {
                let mut branch = vec![root];
                let mut visited = BTreeSet::new();
                while let Some(id) = branch.pop() {
                    if !visited.insert(id) {
                        continue;
                    }
                    affected.insert(id);
                    if let Some(children) = self.command.children.get(&id) {
                        branch.extend(children.iter().copied());
                    }
                }
            }
            let allocation = r
                .preview
                .formations
                .iter()
                .filter_map(|&id| r.preview.destination_for(id));
            for id in r
                .preview
                .formations
                .iter()
                .copied()
                .chain(destination)
                .chain(allocation)
            {
                let mut cursor = Some(id);
                while let Some(id) = cursor {
                    affected.insert(id);
                    cursor = self
                        .oob
                        .effective_parent(id, self.clock.elapsed())
                        .map(FormationRecord::id);
                }
            }
        }
        affected
    }

    pub(super) fn command_handoff_pending(&self, id: FormationId) -> bool {
        self.intelligence.observations.pending.contains(&id)
    }

    /// Validate identities and accounting, preserving the last known access
    /// classification across restoration before supply fields are rebuilt.
    pub(crate) fn validate_intelligence_observations(&self) -> Result<(), String> {
        let index = &self.intelligence.observations;
        if self.intelligence.controllers.is_empty() {
            return if *index == ObservationIndex::default() {
                Ok(())
            } else {
                Err("inactive intelligence retained observations".into())
            };
        }
        let (max_demand, max_refill) = self.supply_config().map_or((0, 0), |config| {
            let demand = config
                .stationary_demand
                .max(config.engaged_demand)
                .max(config.moving_demand)
                .max(config.headquarters_demand)
                .max(config.headquarters_active_demand);
            let refill = config
                .battalion_refill_limit
                .max(config.headquarters_refill_limit);
            (u64::from(demand), u64::from(refill))
        });
        if index.membership != Some(self.operational_membership_revision)
            || index.membership != self.command.graph_revision
            || index.cycle != self.supply.completed_cycles()
            || index.handoff_revision != self.handoff_revision()
            || index.pending != self.pending_intelligence_handoffs()
            || index
                .access
                .keys()
                .any(|id| !self.supply.stocks.contains_key(id))
            || (index.cycle == 0 && !index.access.is_empty())
            || !index.signals.keys().eq(self.command.depths.keys())
            || index.signals.values().any(|s| {
                s.manoeuvre_units > self.units.len()
                    || s.consumers > self.units.len()
                    || s.in_combat > s.manoeuvre_units
                    || s.manual_orders > s.manoeuvre_units
                    || s.available_power > s.manoeuvre_units as u64 * u64::from(u32::MAX)
                    || s.demand > s.consumers as u64 * max_demand
                    || s.consumed > s.consumers as u64 * max_demand
                    || s.refill > s.consumers as u64 * max_refill
                    || s.demand < s.consumers as u64
                    || s.inaccessible.saturating_add(s.unknown) > s.consumers
                    || s.organisation > s.max_organisation
                    || s.max_organisation > self.units.len() as u64 * u64::from(u16::MAX)
                    || s.weighted_stock > s.demand.saturating_mul(10_000)
            })
        {
            return Err("invalid retained commander observations".into());
        }
        Ok(())
    }
}
