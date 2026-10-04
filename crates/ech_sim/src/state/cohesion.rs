use super::defensive::local_cells;
use super::*;
use crate::cohesion::*;
use crate::defensive::{DefensiveOperation, DefensiveResponseKind};

impl GameState {
    /// Passive repair explanations; bounded route failure deliberately does not
    /// claim whether a longer route exists outside the solver's horizon.
    pub fn critical_gap_diagnostics(
        &self,
        source: FrontLineOrderId,
    ) -> Vec<crate::GapRepairDiagnostic> {
        use crate::{GapRepairDiagnostic as D, GapRepairReason as R};
        if self.fallback_for_source(source).is_some_and(|p| {
            p.phase.holds_responsibility() && p.phase != crate::FallbackPhase::Complete
        }) {
            return vec![D {
                anchor: None,
                reasons: BTreeSet::from([R::IntentionalFallbackRelease]),
            }];
        }
        let Some(observation) = self.frontage_coverage_observation(source) else {
            return Vec::new();
        };
        if !observation.resolved {
            return vec![D {
                anchor: None,
                reasons: BTreeSet::from([R::UnresolvedTopology]),
            }];
        }
        let enabled = self.defensive.records.contains_key(&source)
            || self.offensive_plan_for_source(source).is_some_and(|p| {
                p.execution.phase == crate::OffensiveExecutionPhase::Active
                    && p.participant_scope.is_none()
            });
        observation
            .windows
            .iter()
            .filter(|w| w.condition == FrontageCoverageCondition::CriticalGap)
            .map(|w| {
                enabled
                    .then(|| self.gap_diagnostics.get(&source))
                    .flatten()
                    .and_then(|diagnostics| diagnostics.iter().find(|d| d.anchor == Some(w.anchor)))
                    .cloned()
                    .unwrap_or_else(|| D {
                        anchor: Some(w.anchor),
                        reasons: BTreeSet::from([if enabled {
                            R::AwaitingLocalEvaluation
                        } else {
                            R::LocalResponseDisabled
                        }]),
                    })
            })
            .collect()
    }
    pub(super) fn refresh_coverage_assignments(
        &mut self,
        record: &mut DefensiveOperation,
        topology: &crate::EffectiveFrontageTopology,
    ) {
        let previous = std::mem::take(&mut record.coverage_assignments);
        for (unit, mut duty) in previous {
            let component =
                super::defensive::migrated_component(topology, duty.component, duty.target);
            let valid = record.participants.contains(&unit)
                && !self.defensive_manual(unit)
                && self.unit(unit).is_some_and(Unit::is_organised_combat_unit)
                && self.coverage_friendly_cell(record.faction, duty.target)
                && (self
                    .unit(unit)
                    .is_some_and(|u| u.position().distance_to(duty.target) <= 1)
                    || self.orders.get(&unit).is_some_and(|o| {
                        o.status().is_active()
                            && o.source()
                                == (MovementPlanSource::DefensiveResponse {
                                    source: record.source,
                                })
                            && o.destination() == Some(duty.target)
                            && o.remaining_path()
                                .iter()
                                .all(|cell| self.coverage_friendly_cell(record.faction, *cell))
                    }))
                && component
                    .and_then(|id| topology.component(id))
                    .is_some_and(|c| {
                        self.defensive_positions(record.source, c)
                            .contains(&duty.target)
                    });
            if valid {
                if let Some(component) = component {
                    duty.component = component;
                }
                record.coverage_assignments.insert(unit, duty);
            } else {
                if self
                    .orders
                    .get(&unit)
                    .is_some_and(|o| o.destination() == Some(duty.target))
                {
                    self.clear_defensive_movement(record.source, unit);
                }
                self.request_operational_reintegration(unit);
            }
        }
        record
            .gap_reserve_units
            .retain(|unit| record.missions.contains_key(unit));
    }

    /// Repair actual absence using existing response movement and a retained duty.
    /// Desired reserve power never vetoes an admissible minimum-coverage repair.
    pub(super) fn repair_frontage_coverage(&mut self, record: &mut DefensiveOperation, now: u64) {
        self.gap_diagnostics.remove(&record.source);
        self.record_work(crate::WorkMetric::CoverageEvaluations, 1);
        let Some(observation) =
            self.derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
        else {
            return;
        };
        let mut deficits = observation
            .windows
            .into_iter()
            .filter(|w| w.condition >= FrontageCoverageCondition::Gap)
            .collect::<Vec<_>>();
        deficits.sort_by_key(|w| (Reverse(w.condition), w.component, w.anchor));
        for deficit in deficits {
            let Some(current) =
                self.derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
            else {
                continue;
            };
            if current
                .windows
                .iter()
                .find(|w| w.component == deficit.component && w.anchor == deficit.anchor)
                .is_none_or(|w| w.present_power + w.incoming_power >= w.required_power)
            {
                continue;
            }
            let mut reasons = BTreeSet::new();
            let local_candidates = local_cells(
                deficit.anchor,
                record.intent.posture.rules().response_radius,
            )
            .into_iter()
            .flat_map(|c| self.occupants_at(c).iter().copied())
            .filter(|id| record.participants.contains(id))
            .collect::<Vec<_>>();
            if local_candidates.is_empty() {
                reasons.insert(crate::GapRepairReason::NoCandidateWithinResponseRadius);
            }
            let mut candidates = local_candidates
                .into_iter()
                .filter(|id| {
                    use crate::GapRepairReason as R;
                    let reason = if self.front_line_assignment_by_unit.get(id)
                        != Some(&record.source)
                        || !self.reserve_authority_permits(record.owner, *id)
                    {
                        Some(R::OutsideAuthority)
                    } else if self.defensive_manual(*id) {
                        Some(R::ManualOrder)
                    } else if self.offensive.controllers.contains_key(id)
                        || self.engagement_for_unit(*id).is_some()
                        || record.missions.contains_key(id)
                    {
                        Some(R::HardCommitment)
                    } else if record.retained_until.contains_key(id)
                        || (self.coherent_reserve_holds(*id)
                            && deficit.condition != FrontageCoverageCondition::CriticalGap)
                    {
                        Some(R::RetainedDuty)
                    } else if !self.unit(*id).is_some_and(Unit::is_organised_combat_unit) {
                        Some(R::UnavailableCombatPower)
                    } else if !self.defensive_available(record, *id) {
                        Some(R::HardCommitment)
                    } else if !self.coverage_repair_donor_safe(record, *id, deficit.condition) {
                        Some(R::DonorWouldOpenGap)
                    } else {
                        None
                    };
                    if let Some(reason) = reason {
                        reasons.insert(reason);
                        false
                    } else {
                        true
                    }
                })
                .collect::<Vec<_>>();
            candidates.sort_by_key(|id| {
                let assigned_here = self.front_line_order(record.source).is_some_and(|line| {
                    line.deployment()
                        .assignments()
                        .iter()
                        .any(|a| a.unit_id() == *id && a.target() == deficit.anchor)
                });
                let reserve = record.reserves.get(id);
                let rank = if assigned_here && reserve.is_none() {
                    0
                } else if reserve.is_some_and(|r| r.component == deficit.component) {
                    1
                } else if reserve.is_none() {
                    2
                } else {
                    3
                };
                (
                    rank,
                    self.unit(*id)
                        .map_or(u64::MAX, |u| u.position().distance_to(deficit.anchor)),
                    *id,
                )
            });
            candidates.dedup();
            if candidates.len() > record.intent.posture.rules().candidate_limit {
                reasons.insert(crate::GapRepairReason::CandidateBudget);
            }
            let mut repair_admitted = false;
            for unit in candidates
                .into_iter()
                .take(record.intent.posture.rules().candidate_limit)
            {
                if !self.coverage_repair_donor_safe(record, unit, deficit.condition) {
                    reasons.insert(crate::GapRepairReason::DonorWouldOpenGap);
                    continue;
                }
                if record.next_response == u64::MAX {
                    reasons.insert(crate::GapRepairReason::ResponseIdentityExhausted);
                    break;
                }
                if !self.defensive_move(record, unit, deficit.anchor) {
                    reasons.insert(
                        if self.blocking_occupant_for(unit, deficit.anchor).is_some() {
                            crate::GapRepairReason::CapacityRestriction
                        } else {
                            crate::GapRepairReason::RouteUnavailableWithinBudget
                        },
                    );
                    continue;
                }
                repair_admitted = true;
                self.commit_reserve_unit(record.owner, unit);
                if record.reserves.remove(&unit).is_some() {
                    record.gap_reserve_units.insert(unit);
                }
                record.coverage_assignments.insert(
                    unit,
                    CoverageAssignment {
                        component: deficit.component,
                        target: deficit.anchor,
                    },
                );
                let id = record.next_response;
                record.next_response += 1;
                record.responses.insert(
                    id,
                    crate::DefensiveResponse {
                        relieved_unit: None,
                        threat_started_at: now,
                        id,
                        threat: deficit.anchor,
                        component: deficit.component,
                        kind: DefensiveResponseKind::EmergencyPlug,
                        target: deficit.anchor,
                        units: BTreeSet::from([unit]),
                        status: crate::DefensiveResponseStatus::Moving,
                        offensive_plan: None,
                    },
                );
                record.active_responses.insert(id);
                record.missions.insert(unit, id);
                record.replenish_after =
                    now.saturating_add(record.intent.posture.rules().quiet_ticks);
                self.record_work(crate::WorkMetric::CoverageRepairs, 1);
                if deficit.condition != FrontageCoverageCondition::CriticalGap
                    || self
                        .derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
                        .is_some_and(|o| {
                            o.windows
                                .iter()
                                .find(|w| {
                                    w.component == deficit.component && w.anchor == deficit.anchor
                                })
                                .is_none_or(|w| {
                                    w.present_power + w.incoming_power >= w.required_power
                                })
                        })
                {
                    break;
                }
            }
            if self
                .derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
                .is_some_and(|o| {
                    o.windows.iter().any(|w| {
                        w.component == deficit.component
                            && w.anchor == deficit.anchor
                            && w.condition == FrontageCoverageCondition::CriticalGap
                    })
                })
            {
                if repair_admitted {
                    reasons.insert(crate::GapRepairReason::InsufficientPower);
                }
                if reasons.is_empty() {
                    reasons.insert(crate::GapRepairReason::NoEligibleUnit);
                }
                self.gap_diagnostics.entry(record.source).or_default().push(
                    crate::GapRepairDiagnostic {
                        anchor: Some(deficit.anchor),
                        reasons,
                    },
                );
            }
        }
    }

    /// Current committed responsibility and physical coverage, without projection,
    /// pathfinding, planning, or changes to retained state.
    pub fn frontage_coverage_observation(
        &self,
        source: FrontLineOrderId,
    ) -> Option<FrontageCoverageObservation> {
        self.derive_frontage_coverage(
            source,
            self.defensive.records.get(&source),
            &BTreeSet::new(),
        )
    }

    pub(super) fn derive_frontage_coverage(
        &self,
        source: FrontLineOrderId,
        record: Option<&DefensiveOperation>,
        excluded: &BTreeSet<UnitId>,
    ) -> Option<FrontageCoverageObservation> {
        let holds = self
            .offensive_plan_for_source(source)
            .filter(|p| p.execution.phase == crate::OffensiveExecutionPhase::Active)
            .map(|p| &p.execution.safety.holds);
        self.derive_coverage_with_offensive_holds(source, record, excluded, holds)
    }

    pub(super) fn derive_coverage_with_offensive_holds(
        &self,
        source: FrontLineOrderId,
        record: Option<&DefensiveOperation>,
        excluded: &BTreeSet<UnitId>,
        holds: Option<&BTreeMap<UnitId, CoverageAssignment>>,
    ) -> Option<FrontageCoverageObservation> {
        let line = self.front_line_order(source)?;
        let topology = self.committed_frontage_topology(source)?;
        let rules = FrontageCoverageRules::default();
        let mut observation = FrontageCoverageObservation {
            source,
            generation: topology.generation,
            resolved: topology.unresolved.is_none()
                && !self
                    .pending_front_line_reconciliation
                    .get(&source)
                    .is_some_and(|r| r.projection),
            windows: Vec::new(),
            closing_units: BTreeSet::new(),
            reserve_gap_units: BTreeSet::new(),
        };
        if !observation.resolved {
            return Some(observation);
        }
        let mut windows = BTreeMap::new();
        let mut sector_by_unit = BTreeMap::new();
        for sector in &topology.sectors {
            for unit in &sector.units {
                sector_by_unit.insert(*unit, sector.formation);
            }
        }
        for component in &topology.components {
            for anchor in self.defensive_positions(source, component) {
                let formation = topology
                    .sectors
                    .iter()
                    .find(|s| s.component == component.id && s.positions.contains(&anchor))
                    .map_or(line.commanding_formation(), |s| s.formation);
                windows
                    .entry((component.id, anchor))
                    .or_insert(FrontageCoverageWindow {
                        component: component.id,
                        formation,
                        anchor,
                        required_power: rules.minimum_window_power,
                        assigned_power: 0,
                        present_power: 0,
                        incoming_power: 0,
                        condition: FrontageCoverageCondition::Gap,
                    });
            }
        }
        let targets = line
            .deployment()
            .assignments()
            .iter()
            .map(|a| (a.unit_id(), a.target()))
            .collect::<BTreeMap<_, _>>();
        for &id in line.deployment().unit_ids() {
            if excluded.contains(&id)
                || self.front_line_assignment_by_unit.get(&id) != Some(&source)
                || self.defensive_manual(id)
                || (self.coherent_reserve_holds(id) && !holds.is_some_and(|h| h.contains_key(&id)))
                || (record.is_some_and(|r| r.reserves.contains_key(&id))
                    && !holds.is_some_and(|h| h.contains_key(&id)))
            {
                continue;
            }
            let Some(unit) = self.unit(id).filter(|u| u.is_organised_combat_unit()) else {
                continue;
            };
            let offensive_moving = self
                .destination_intents
                .get(&id)
                .is_some_and(|i| i.status().is_active());
            if offensive_moving {
                continue;
            }
            let offensive_duty = holds.and_then(|h| h.get(&id));
            let duty =
                offensive_duty.or_else(|| record.and_then(|r| r.coverage_assignments.get(&id)));
            let mission = record
                .and_then(|r| r.missions.get(&id).and_then(|m| r.responses.get(m)))
                .filter(|r| r.offensive_plan.is_none());
            let fallback_target = self
                .fallback_for_source(source)
                .filter(|p| p.phase == crate::FallbackPhase::Complete)
                .and_then(|p| p.segments.iter().find_map(|s| s.targets.get(&id).copied()));
            let anchor = duty
                .map(|d| d.target)
                .or_else(|| mission.map(|m| m.target))
                .or(fallback_target)
                .or_else(|| targets.get(&id).copied())
                // Rear surplus/support retains its actual local combat contribution;
                // primary physical assignment is not combat-coverage membership.
                .or_else(|| {
                    let component = *topology.responsibilities.get(&id)?;
                    local_cells(unit.position(), 1)
                        .into_iter()
                        .filter(|cell| windows.contains_key(&(component, *cell)))
                        .min_by_key(|cell| (unit.position().distance_to(*cell), *cell))
                });
            let component = duty
                .map(|d| d.component)
                .or_else(|| mission.map(|m| m.component))
                .or_else(|| topology.responsibilities.get(&id).copied());
            let (Some(anchor), Some(component)) = (anchor, component) else {
                continue;
            };
            let formation = sector_by_unit.get(&id).copied();
            let mut supported = local_cells(anchor, rules.span_radius)
                .into_iter()
                .filter_map(|cell| {
                    windows
                        .get(&(component, cell))
                        .map(|w| ((component, cell), w.formation))
                })
                .filter(|(_, owner)| {
                    duty.is_some()
                        || mission.is_some()
                        || fallback_target.is_some()
                        || formation.is_none_or(|f| f == *owner)
                })
                .map(|(key, _)| key)
                .collect::<Vec<_>>();
            supported.sort_by_key(|(_, cell)| (cell.distance_to(anchor), *cell));
            supported.truncate(rules.maximum_windows_per_unit);
            if supported.is_empty() {
                continue;
            }
            let power = u64::from(aggregate_combat_value(&self.units, &[id], false));
            let count = supported.len() as u64;
            let route = self.orders.get(&id).filter(|o| o.status().is_active());
            let incoming = self.relocation_owner(id).is_none()
                && route.is_some_and(|o| {
                    o.destination() == Some(anchor)
                        && matches!(o.status(), OrderStatus::Waiting | OrderStatus::Moving)
                        && !matches!(
                            o.source(),
                            MovementPlanSource::Direct | MovementPlanSource::GroupArea
                        )
                        && o.remaining_path()
                            .iter()
                            .all(|step| self.coverage_friendly_cell(unit.faction(), *step))
                });
            let stationary = route.is_none()
                && !self
                    .engagement_for_unit(id)
                    .and_then(|c| self.combat(c))
                    .is_some_and(|c| c.attackers().any(|p| p.unit_id() == id));
            for (index, key) in supported.into_iter().enumerate() {
                let share = power / count + u64::from((index as u64) < power % count);
                let present = stationary
                    && unit.position().distance_to(key.1) <= 1
                    && self.coverage_friendly_cell(unit.faction(), key.1);
                if let Some(window) = windows.get_mut(&key) {
                    window.assigned_power += share;
                    if present {
                        window.present_power += share;
                    } else if incoming {
                        window.incoming_power += share;
                    }
                }
            }
            if (offensive_duty.is_some()
                || mission.is_some_and(|m| m.kind == DefensiveResponseKind::EmergencyPlug))
                && incoming
            {
                observation.closing_units.insert(id);
                if record.is_some_and(|r| r.gap_reserve_units.contains(&id))
                    || self
                        .offensive_plan_for_source(source)
                        .is_some_and(|p| p.execution.safety.reserve_donors.contains(&id))
                {
                    observation.reserve_gap_units.insert(id);
                }
            }
        }
        for window in windows.values_mut() {
            let enemy = local_cells(window.anchor, 1)
                .into_iter()
                .flat_map(|c| self.occupants_at(c))
                .any(|id| {
                    self.unit(*id)
                        .is_some_and(|u| u.is_on_map() && u.faction() != line.owning_faction())
                });
            window.condition = if window.present_power >= window.required_power {
                FrontageCoverageCondition::Covered
            } else if window.present_power > 0 || window.incoming_power >= window.required_power {
                FrontageCoverageCondition::Thin
            } else if enemy {
                FrontageCoverageCondition::CriticalGap
            } else {
                FrontageCoverageCondition::Gap
            };
        }
        observation.windows = windows.into_values().collect();
        Some(observation)
    }

    pub(super) fn coverage_friendly_cell(&self, faction: FactionId, cell: MicroHexCoord) -> bool {
        self.control_at(cell) == Some(TerritorialControl::Controlled(faction))
            && self.map.get(cell).is_some_and(|tile| tile.is_traversable())
            && self
                .occupants_at(cell)
                .iter()
                .all(|id| self.unit(*id).is_none_or(|u| u.faction() == faction))
    }

    pub(crate) fn coverage_donors_are_safe(
        &self,
        source: FrontLineOrderId,
        units: &BTreeSet<UnitId>,
    ) -> bool {
        self.coverage_removal_safe(source, self.defensive.records.get(&source), units)
    }

    /// Critical repair may borrow quiet/thin coverage, but never create or worsen
    /// another Critical window. Ordinary reserve and response donors remain strict.
    fn coverage_repair_donor_safe(
        &self,
        record: &DefensiveOperation,
        unit: UnitId,
        condition: FrontageCoverageCondition,
    ) -> bool {
        if condition != FrontageCoverageCondition::CriticalGap {
            return self.coverage_power_removal_safe(
                record.source,
                Some(record),
                &BTreeSet::from([unit]),
            );
        }
        let Some(before) =
            self.derive_frontage_coverage(record.source, Some(record), &BTreeSet::new())
        else {
            return false;
        };
        let Some(after) =
            self.derive_frontage_coverage(record.source, Some(record), &BTreeSet::from([unit]))
        else {
            return false;
        };
        preserves_critical_coverage(&before, &after)
    }

    pub(super) fn coverage_removal_safe(
        &self,
        source: FrontLineOrderId,
        record: Option<&DefensiveOperation>,
        units: &BTreeSet<UnitId>,
    ) -> bool {
        if !self.physical_donors_safe(source, units) {
            return false;
        }
        self.coverage_power_removal_safe(source, record, units)
    }

    pub(super) fn coverage_power_removal_safe(
        &self,
        source: FrontLineOrderId,
        record: Option<&DefensiveOperation>,
        units: &BTreeSet<UnitId>,
    ) -> bool {
        let Some(before) = self.derive_frontage_coverage(source, record, &BTreeSet::new()) else {
            return false;
        };
        let Some(after) = self.derive_frontage_coverage(source, record, units) else {
            return false;
        };
        before.resolved
            && after.resolved
            && before.windows.iter().zip(&after.windows).all(|(a, b)| {
                let previous = a.present_power + a.incoming_power;
                let remaining = b.present_power + b.incoming_power;
                remaining >= previous.min(a.required_power)
                    && b.present_power >= a.present_power.min(a.required_power)
            })
    }

    pub(crate) fn request_operational_reintegration(&mut self, unit: UnitId) {
        self.reintegration.pending.insert(unit);
    }

    /// Passive last arbitration decision; no task ownership is inferred from UI.
    pub fn operational_reintegration_decision(
        &self,
        unit: UnitId,
    ) -> Option<OperationalReintegrationDecision> {
        self.reintegration.decisions.get(&unit).copied()
    }

    pub(super) fn process_operational_reintegration(&mut self) {
        for unit in std::mem::take(&mut self.reintegration.pending) {
            self.record_work(crate::WorkMetric::OperationalReintegrations, 1);
            if !self.unit(unit).is_some_and(Unit::is_organised_combat_unit) {
                self.reintegration.decisions.remove(&unit);
                continue;
            }
            let source = self.front_line_assignment_by_unit.get(&unit).copied();
            let decision = if self.defensive_manual(unit) {
                OperationalReintegrationDecision::Manual
            } else if let Some(source) = source {
                self.wake_defensive_source(source);
                self.mark_front_line_pending(source, FrontLineReconcileRequest::readiness());
                if self.offensive.controllers.contains_key(&unit) {
                    self.offensive.pending.insert(unit);
                }
                if self.player_offensive_reserves(source) {
                    if self
                        .offensive_plan_for_source(source)
                        .is_some_and(|p| p.execution.safety.holds.contains_key(&unit))
                    {
                        OperationalReintegrationDecision::Coverage
                    } else {
                        OperationalReintegrationDecision::ExplicitOffensive
                    }
                } else if self.defensive_holds_unit(source, unit) {
                    OperationalReintegrationDecision::AutomaticMission
                } else if self.frontage_coverage_observation(source).is_some_and(|o| {
                    o.windows
                        .iter()
                        .any(|w| w.condition >= FrontageCoverageCondition::Gap)
                }) {
                    OperationalReintegrationDecision::Coverage
                } else if self.offensive.controllers.contains_key(&unit) {
                    OperationalReintegrationDecision::Offensive
                } else if self
                    .defensive
                    .records
                    .get(&source)
                    .is_some_and(|r| r.reserve_available_power < r.reserve_target_power)
                {
                    OperationalReintegrationDecision::Reserve
                } else {
                    OperationalReintegrationDecision::Frontage
                }
            } else {
                OperationalReintegrationDecision::Standby
            };
            self.reintegration.decisions.insert(unit, decision);
        }
    }
}

/// Compare the exact committed windows, keeping removal tests independent of
/// simulation policy, caches and presentation. Moving power into a Critical gap
/// may leave a quiet Gap, but must not create another Critical gap or deepen one.
pub(super) fn preserves_critical_coverage(
    before: &FrontageCoverageObservation,
    after: &FrontageCoverageObservation,
) -> bool {
    before.resolved
        && after.resolved
        && before.windows.len() == after.windows.len()
        && before.windows.iter().zip(&after.windows).all(|(a, b)| {
            a.component == b.component
                && a.anchor == b.anchor
                && (b.condition != FrontageCoverageCondition::CriticalGap
                    || (a.condition == FrontageCoverageCondition::CriticalGap
                        && b.present_power + b.incoming_power
                            >= a.present_power + a.incoming_power))
        })
}
