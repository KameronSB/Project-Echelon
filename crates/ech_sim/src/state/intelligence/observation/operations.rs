//! Read only committed, source-local operation facts. An inherited sector does
//! not confer control over the parent plan or its reserves.
use super::*;

impl GameState {
    pub(super) fn command_coverage(
        &self,
        source: FrontLineOrderId,
        formation: FormationId,
        side: FactionId,
        children: &mut [SubordinateAssessment],
    ) -> Option<CommandCoverage> {
        let mut total = CommandCoverage::default();
        if let Some(army) = self.army_delegation(source) {
            // The Army source never has a Battalion roster. A missing child
            // invalidates this aggregate rather than presenting partial coverage.
            if army.army != formation || army.children.is_empty() {
                return None;
            }
            for (&corps, &child) in &army.children {
                if self.command.parents.get(&corps) != Some(&formation) {
                    return None;
                }
                self.include_line_coverage(child, corps, side, &mut total, children)?;
            }
        } else {
            self.include_line_coverage(source, formation, side, &mut total, children)?;
        }
        Some(total)
    }

    fn include_line_coverage(
        &self,
        source: FrontLineOrderId,
        formation: FormationId,
        side: FactionId,
        total: &mut CommandCoverage,
        children: &mut [SubordinateAssessment],
    ) -> Option<()> {
        use FrontageCoverageCondition::{CriticalGap, Gap, Thin};
        let line = self.front_line_order(source)?;
        if line.owning_faction() != side {
            return None;
        }
        let inherited = line.commanding_formation() != formation;
        if inherited && !line.participating_formations().contains(&formation) {
            return None;
        }
        let coverage = self.frontage_coverage_observation(source)?;
        if !coverage.resolved {
            return None;
        }
        let physical = self.physical_frontage_observation(source)?;
        if !physical.resolved {
            return None;
        }
        let mut cells = BTreeSet::new();
        let mut gaps = BTreeMap::<FormationId, usize>::new();
        for window in &coverage.windows {
            if inherited && window.formation != formation {
                continue;
            }
            cells.insert(window.anchor);
            total.frontage += 1;
            total.gaps += usize::from(matches!(window.condition, Gap | CriticalGap));
            total.thin += usize::from(window.condition == Thin);
            total.required_power += window.required_power;
            total.assigned_power += window.assigned_power;
            total.present_power += window.present_power;
            total.incoming_power += window.incoming_power;
            let gap = usize::from(window.condition == CriticalGap);
            total.critical_gaps += gap;
            *gaps.entry(window.formation).or_default() += gap;
        }
        for p in &physical.positions {
            if cells.contains(&p.coordinate) {
                total.occupied += usize::from(p.primary.is_some());
                total.incoming += usize::from(p.incoming.is_some());
            }
        }
        for child in children {
            if child.formation == formation {
                child.critical_gaps = gaps.values().sum();
            } else if let Some(&count) = gaps.get(&child.formation) {
                child.critical_gaps = count;
            }
        }
        Some(())
    }

    pub(super) fn holding_reserve_owner(&self, formation: FormationId) -> Option<FormationId> {
        let mut cursor = formation;
        loop {
            if let Some(r) = self.reserve_formation(cursor)
                && r.committed.len() < r.participants.len()
            {
                return Some(r.owner);
            }
            cursor = *self.command.parents.get(&cursor)?;
        }
    }

    pub(in crate::state) fn observe_owned_reserve(
        &self,
        side: FactionId,
        owner: FormationId,
        formation: FormationId,
    ) -> Option<CommandReserve> {
        let r = self.check_reserve_commit(side, owner, formation).ok()?;
        let country = self.command_formation_country(owner);
        let child_source = self.front_line_by_formation.get(&formation).copied();
        let eligible = self.check_reserve_designation(side, owner, formation, true).is_ok()
            && self.command_formation_country(formation) == self.command_formation_country(owner)
            && !self.command_handoff_pending(owner)
            && self.holding_reserve_owner(owner).is_none()
            && r.committed.is_empty() && !r.participants.is_empty()
            && r.manual_units.is_empty() && r.withdrawing.is_empty()
            && matches!(r.state, ReserveFormationState::Coherent | ReserveFormationState::Staging)
            && child_source.is_none_or(|source| {
                self.committed_frontage_topology(source).is_some_and(|t| t.unresolved.is_none() && t.components.len() == 1)
                    && self.offensive_plan_for_source(source).is_none()
                    && !self.fallback_for_source(source).is_some_and(|p| p.phase.holds_responsibility())
            })
            // Army commit can implicitly Execute a child objective. That is a
            // separate permission and cannot be smuggled through reserve release.
            && !self.front_line_by_formation.get(&owner)
                .and_then(|id| self.army_delegation(*id))
                .is_some_and(|d| d.child_objectives.contains_key(&formation))
            && r.participants.iter().all(|&id| {
                self.command.reserve_by_unit.get(&id) == Some(&formation)
                    && (!self.countries.explicit || self.unit_country(id)==country)
                    && self.reserve_authority_permits(owner, id)
                    && self.command.unit_formations.get(&id).is_some_and(|&leaf| {
                        self.oob.is_effective_ancestor_of(formation, leaf, self.clock.elapsed())
                    })
                    && self.unit(id).is_some_and(|unit| unit.faction() == side && unit.is_organised_combat_unit())
                    && !self.defensive_manual(id) && self.engagement_for_unit(id).is_none()
                    && !self.has_active_destination_intent(id)
                    && !self.offensive.controllers.contains_key(&id)
                    && self.front_line_assignment_by_unit.get(&id).is_none_or(|&source| {
                        !self.fallback_holds_unit(source, id) && !self.objective_holds_unit(source, id)
                            && self.defensive_operation(source).is_none_or(|d| {
                                !d.missions.contains_key(&id) && !d.coverage_assignments.contains_key(&id)
                                    && !d.retained_until.contains_key(&id)
                            })
                    })
            });
        Some(CommandReserve {
            formation,
            state: r.state,
            revision: r.revision,
            participants: r.participants.len(),
            committed: r.committed.len(),
            eligible,
        })
    }

    pub(in crate::state) fn command_offensive(
        &self,
        formation: FormationId,
        plan: &OffensivePlan,
    ) -> CommandOffensive {
        let execution = &plan.execution;
        let delegated =
            formation != plan.owner || self.command.army_by_child_source.contains_key(&plan.source);
        let mut report = CommandOffensive {
            id: plan.id,
            revision: plan.revision,
            phase: execution.phase,
            lifecycle: execution.reorganisation.lifecycle,
            culmination: execution.reorganisation.reason,
            failed_contacts: 0,
            failed_participants: 0,
            failed_breakthrough: false,
            participants: 0,
            satisfied: 0,
            objectives: plan.objective_cells.len(),
            objectives_held: plan
                .objective_cells
                .iter()
                .filter(|&&cell| {
                    self.control_at(cell) == Some(TerritorialControl::Controlled(plan.faction))
                })
                .count(),
            delegated,
            scoped: false,
            children: Vec::new(),
            safe: !delegated,
        };
        self.include_offensive(plan, &mut report);
        if let Some(d) = self.army_delegation(plan.source) {
            report.safe &= d.offensive == Some(plan.id)
                && d.army == formation
                && !d.child_objectives.is_empty()
                && d.overrides.is_empty();
            for (&corps, &original) in &d.child_objectives {
                let id = d.overrides.get(&corps).copied().unwrap_or(original);
                let Some(child) = self.offensive_plan(id).filter(|p| {
                    p.owner == corps
                        && p.faction == plan.faction
                        && d.children.get(&corps) == Some(&p.source)
                        && self.command.parents.get(&corps) == Some(&formation)
                }) else {
                    report.safe = false;
                    continue;
                };
                report.children.push((corps, id, child.revision));
                report.safe &= child.execution.phase == execution.phase
                    && self.holding_reserve_owner(corps).is_none()
                    && self.command_formation_country(corps)
                        == self.command_formation_country(formation)
                    && !self
                        .fallback_for_source(child.source)
                        .is_some_and(|p| p.phase.holds_responsibility());
                self.include_offensive(child, &mut report);
            }
        }
        report.safe &= report.participants > 0
            && report.failed_participants == 0
            && report.failed_contacts == 0
            && !report.failed_breakthrough
            && !report.scoped;
        report
    }

    fn include_offensive(&self, plan: &OffensivePlan, report: &mut CommandOffensive) {
        let execution = &plan.execution;
        let country = self.command_formation_country(plan.owner);
        report.failed_contacts += execution.failed_contacts.len();
        report.failed_breakthrough |= execution.breakthroughs.commitments.iter().any(|(&id, c)| {
            c.halt_reason == Some(crate::OffensiveExploitationHaltReason::FailedContact)
                || (execution.breakthroughs.is_committed(id)
                    && self.destination_intent(id).is_some_and(|i| {
                        i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                            && Some(i.revision()) != c.acknowledged_failure_revision
                            && match i.status() {
                                DestinationIntentStatus::Failed { .. } => true,
                                DestinationIntentStatus::WaitingForCombat { combat_id, .. } => {
                                    self.engagement_for_unit(id) != Some(combat_id)
                                }
                                _ => false,
                            }
                    }))
        });
        report.scoped |=
            plan.participant_scope.is_some() || self.point_objective_for_plan(plan.id).is_some();
        report.safe &= self.offensive_plan_status(plan.id) == Some(OffensivePlanStatus::Ready)
            && execution.suspended.is_none()
            && matches!(
                execution.phase,
                OffensiveExecutionPhase::Active | OffensiveExecutionPhase::Paused
            )
            && matches!(
                execution.reorganisation.lifecycle,
                OffensiveLifecycle::Executing | OffensiveLifecycle::Ready
            )
            && execution.reorganisation.reason
                != Some(CulminationReason::FailedContactRequiresReactivation);
        // The admitted snapshot, not the current hierarchy, determines which
        // participants are protected and which failures belong to this plan.
        for p in &execution.participants {
            if p.status == OffensiveParticipantStatus::Removed {
                continue;
            }
            let id = p.unit_id;
            report.participants += 1;
            report.satisfied += usize::from(p.status == OffensiveParticipantStatus::Satisfied);
            // A terminal intent can precede its participant latch by one
            // planner pass. Do not let a pause obscure that pending failure.
            let pending_failure = p.status == OffensiveParticipantStatus::Advancing
                && self.destination_intent(id).is_some_and(|i| {
                    i.source() == (DestinationIntentSource::OffensivePlan { plan_id: plan.id })
                        && matches!(
                            i.status(),
                            DestinationIntentStatus::Failed { .. }
                                | DestinationIntentStatus::Cancelled { .. }
                        )
                });
            report.failed_participants +=
                usize::from(p.status == OffensiveParticipantStatus::Failed || pending_failure);
            let controller = self.offensive.controllers.get(&id).copied();
            report.safe &= self
                .unit(id)
                .is_some_and(|u| u.is_on_map() && u.faction() == plan.faction)
                && (!self.countries.explicit || self.unit_country(id) == country)
                && !self.has_offensive_manual_override(plan.id, id)
                && !self.defensive_manual(id)
                && self.engagement_for_unit(id).is_none()
                && self.command.unit_formations.get(&id).is_some_and(|&leaf| {
                    self.oob
                        .is_effective_ancestor_of(plan.owner, leaf, self.clock.elapsed())
                })
                && match execution.phase {
                    OffensiveExecutionPhase::Active => controller == Some(plan.id),
                    OffensiveExecutionPhase::Paused => controller.is_none(),
                    _ => false,
                };
        }
    }
}
