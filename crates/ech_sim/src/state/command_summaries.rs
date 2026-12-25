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
        self.refresh_summaries_after_tick(&[]);
    }

    pub(super) fn refresh_summaries_after_tick(&mut self, changed: &[UnitId]) {
        // A child can dirty only its immediate parent. Batch by depth so a
        // simultaneous march never builds a second tree of all dirty leaves.
        let mut pending = BTreeMap::<usize, Vec<FormationId>>::new();
        // Send this tick's changes directly to their depth layer. Sorting
        // there already deduplicates them against queued structural work.
        let leaves = changed.iter().filter_map(|id| {
            if let Some(formation) = self.command.reserve_by_unit.get(id) {
                self.command.reserve_pending.insert(*formation);
            }
            self.command.unit_formations.get(id).copied()
        });
        for id in std::mem::take(&mut self.command.dirty)
            .into_iter()
            .chain(leaves)
        {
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
                u64::from(unit_combat_value(unit, false))
            } else {
                0
            };
            summary.ready_power = if Self::unit_ready(unit, crate::OffensivePosture::Balanced) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_reports_each_pulse_but_reduces_only_changed_readiness() {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = crate::build_provisional_scenario(map).unwrap();
        let id = UnitId::new(1002);
        let leaf = state.oob().battalion_formation_for_unit(id).unwrap().id();
        state
            .set_organisation_recovery_rules(crate::OrganisationRecoveryRules {
                pulse_interval_ticks: 1,
                ..Default::default()
            })
            .unwrap();
        state.units.get_mut(&id).unwrap().apply_combat_losses(70, 0);
        state.refresh_recovery_candidate(id);
        state.refresh_command_graph();
        state.note_command_unit_changes(&[id]);
        state.refresh_operational_summaries();
        let before = state.operational_summary(leaf).unwrap();
        assert!(before.power > 0);
        assert_eq!(before.ready_power, 0);
        let mut transitions = 0;
        for _ in 0..100 {
            if !state.recovery_candidates().any(|unit| unit == id) {
                break;
            }
            let previous = state.operational_summary(leaf).unwrap().ready_power;
            let work = state.work_diagnostics();
            let outcome = state.advance_one_tick_detailed();
            assert!(outcome.changed_units().contains(&id));
            let summary = state.operational_summary(leaf).unwrap();
            let ready = state.offensive_ready(id, crate::OffensivePosture::Balanced);
            assert_eq!(summary.ready_power, if ready { summary.power } else { 0 });
            let changed = u64::from(previous != summary.ready_power);
            assert_eq!(
                state.work_diagnostics().since(work).command_summary_units,
                changed
            );
            transitions += changed;
            // Recomputing every physical leaf must produce identical parent
            // summaries, revisions and anchors across the threshold.
            let incremental = state.command.summaries.clone();
            state.command.dirty.extend(incremental.keys().copied());
            state.refresh_operational_summaries();
            assert_eq!(state.command.summaries, incremental);
        }
        assert_eq!(transitions, 1);
        assert!(!state.recovery_candidates().any(|unit| unit == id));
    }
}
