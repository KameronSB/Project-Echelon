//! Incremental direct-child reduction. Graph rebuilding is a structural event.
use super::*;
use crate::{OffensiveLifecycle, OperationalSummary};

impl GameState {
    pub fn operational_summary(&self, formation: FormationId) -> Option<&OperationalSummary> {
        self.command.summaries.get(&formation)
    }

    /// Current on-map physical Battalions by BattalionType::ALL, including
    /// reserves. Operational reporting has exactly one parent per child.
    #[must_use]
    pub fn battalion_composition(
        &self,
        formation: FormationId,
    ) -> [u32; crate::BattalionType::ALL.len()] {
        self.composition
            .get(&formation)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn rebuild_battalion_composition(&mut self) {
        self.composition.clear();
        // The OOB is already validated, including its timed assignments.
        // A scenario may have no operational graph yet at tick zero.
        for formation in self.oob.formations().filter(|f| f.is_active()) {
            let Some(kind) = formation
                .unit()
                .and_then(|unit| self.units.get(&unit))
                .filter(|u| u.is_on_map())
                .and_then(Unit::battalion_type)
            else {
                continue;
            };
            let mut cursor = Some(formation);
            while let Some(current) = cursor {
                self.composition.entry(current.id()).or_default()[kind as usize] += 1;
                cursor = self
                    .oob
                    .effective_parent(current.id(), self.clock.elapsed());
            }
        }
    }

    pub(super) fn remove_from_composition(&mut self, unit: UnitId) {
        let Some(kind) = self.unit(unit).and_then(Unit::battalion_type) else {
            return;
        };
        let mut cursor = self
            .oob
            .battalion_formation_for_unit(unit)
            .map(FormationRecord::id);
        while let Some(id) = cursor {
            if let Some(counts) = self.composition.get_mut(&id) {
                counts[kind as usize] = counts[kind as usize].saturating_sub(1);
            }
            cursor = self
                .oob
                .effective_parent(id, self.clock.elapsed())
                .map(FormationRecord::id);
        }
    }

    pub(super) fn refresh_command_graph(&mut self) {
        if self.command.graph_revision == Some(self.operational_membership_revision) {
            return;
        }
        self.command.children.clear();
        self.command.parents.clear();
        self.command.unit_formations.clear();
        for record in self.oob.formations() {
            self.command.dirty.insert(record.id());
            if let Some(parent) = self.oob.effective_parent(record.id(), self.clock.elapsed()) {
                self.command.parents.insert(record.id(), parent.id());
                self.command
                    .children
                    .entry(parent.id())
                    .or_default()
                    .push(record.id());
            }
            if let Some(unit) = record.unit() {
                self.command.unit_formations.insert(unit, record.id());
            }
        }
        self.command.depths.clear();
        for record in self.oob.formations() {
            let mut cursor = record.id();
            let mut depth = 0;
            while let Some(parent) = self.command.parents.get(&cursor) {
                cursor = *parent;
                depth += 1;
            }
            self.command.depths.insert(record.id(), depth);
        }
        self.command
            .summaries
            .retain(|id, _| self.oob.formation(*id).is_some());
        self.command.graph_revision = Some(self.operational_membership_revision);
        self.rebuild_battalion_composition();
        self.refresh_fire_support_membership();
        self.refresh_personnel_summary_cache(&[]);
    }

    pub(super) fn note_command_unit_changes(&mut self, units: &[UnitId]) {
        for id in units {
            if let Some(formation) = self.command.unit_formations.get(id) {
                self.command.dirty.insert(*formation);
            }
            if let Some(formation) = self.command.reserve_by_unit.get(id) {
                self.command.reserve_pending.insert(*formation);
            }
        }
    }

    pub(super) fn dirty_command_source(&mut self, source: FrontLineOrderId) {
        self.note_strength_source(source);
        if self.command.graph_revision.is_none() {
            return;
        }
        if let Some(line) = self.front_line_orders.get(&source) {
            self.command.dirty.insert(line.commanding_formation());
        }
    }

    pub(super) fn refresh_operational_summaries(&mut self) {
        // A child can dirty only its immediate parent. Batch by depth so a
        // simultaneous march never builds a second tree of all dirty leaves.
        let mut pending = BTreeMap::<usize, Vec<FormationId>>::new();
        for id in std::mem::take(&mut self.command.dirty) {
            let depth = self.command.depths.get(&id).copied().unwrap_or(0);
            pending.entry(depth).or_default().push(id);
        }
        while let Some((_, mut layer)) = pending.pop_last() {
            // Preserve the original deepest-first, ascending stable ID order.
            layer.sort_unstable();
            layer.dedup();
            for id in layer {
                if let Some(parent) = self.refresh_summary_node(id) {
                    let depth = self.command.depths.get(&parent).copied().unwrap_or(0);
                    pending.entry(depth).or_default().push(parent);
                }
            }
        }
    }

    fn refresh_summary_node(&mut self, id: FormationId) -> Option<FormationId> {
        let record = self.oob.formation(id)?;
        let mut summary = OperationalSummary::default();
        if let Some(unit) = record.unit().and_then(|u| self.unit(u)) {
            self.record_work(crate::WorkMetric::CommandSummaryUnits, 1);
            summary.power = if unit_represents_manoeuvre_strength(unit) {
                u64::from(aggregate_combat_value(&self.units, &[unit.id()], false))
            } else {
                0
            };
            summary.ready_power =
                if self.offensive_ready(unit.id(), crate::OffensivePosture::Balanced) {
                    summary.power
                } else {
                    0
                };
            summary.line_units = usize::from(unit.is_organised_combat_unit());
            summary.anchor = Some(unit.position());
            if self.coherent_reserve_holds(unit.id()) {
                summary.reserve_power = summary.ready_power;
            }
        } else {
            let children = self
                .command
                .children
                .get(&id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            for child in children {
                self.record_work(crate::WorkMetric::CommandSummaryChildren, 1);
                if let Some(s) = self.command.summaries.get(child) {
                    summary.line_units += s.line_units;
                    summary.power = summary.power.saturating_add(s.power);
                    summary.ready_power = summary.ready_power.saturating_add(s.ready_power);
                    summary.reserve_power = summary.reserve_power.saturating_add(s.reserve_power);
                    summary.frontage += s.frontage;
                    summary.critical_gaps += s.critical_gaps;
                    summary.coverage_gaps += s.coverage_gaps;
                    summary.coverage_required_power += s.coverage_required_power;
                    summary.coverage_assigned_power += s.coverage_assigned_power;
                    summary.thin += s.thin;
                    summary.anchor = summary.anchor.or(s.anchor);
                }
            }
        }
        if let Some(source) = self.front_line_by_formation.get(&id).copied() {
            if !self.is_army(id) {
                if let Some(coverage) = self.frontage_coverage_observation(source) {
                    summary.frontage = coverage.windows.len();
                    summary.coverage_required_power =
                        coverage.windows.iter().map(|w| w.required_power).sum();
                    summary.coverage_assigned_power =
                        coverage.windows.iter().map(|w| w.assigned_power).sum();
                    summary.critical_gaps =
                        coverage.count(crate::FrontageCoverageCondition::CriticalGap);
                    summary.thin = coverage.count(crate::FrontageCoverageCondition::Thin);
                    summary.coverage_gaps = summary.critical_gaps
                        + coverage.count(crate::FrontageCoverageCondition::Gap);
                }
                if let Some(defence) = self.defensive_operation(source) {
                    summary.reserve_power = defence.reserve_available_power;
                }
            }
            summary.fallback_phase = self.fallback_for_source(source).map(|p| p.phase);
            if let Some(plan) = self.offensive_plan_for_source(source) {
                summary.objective_complete =
                    plan.execution.phase == crate::OffensiveExecutionPhase::Completed;
                summary.lifecycle = plan.execution.reorganisation.lifecycle;
            } else {
                summary.lifecycle = OffensiveLifecycle::Ready;
            }
        }
        let slot = self.command.summaries.entry(id);
        if let std::collections::btree_map::Entry::Occupied(existing) = &slot {
            summary.revision = existing.get().revision;
            if existing.get() == &summary {
                return None;
            }
        }
        summary.revision = summary.revision.saturating_add(1);
        slot.insert_entry(summary);
        self.note_strength_formation(id);
        self.wake_command_source_observers(id);
        let parent = self.command.parents.get(&id).copied()?;
        if self.is_army(parent)
            && let Some(source) = self.front_line_by_formation.get(&parent)
        {
            self.command.army_pending.insert(*source);
        }
        Some(parent)
    }
}
