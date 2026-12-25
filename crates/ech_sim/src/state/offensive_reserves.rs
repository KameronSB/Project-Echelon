//! Stable reserve selection and bounded, friendly-only rear staging.
use super::*;
use crate::offensive::{OffensivePlan, OffensivePlannerInputs};
use crate::offensive_reserves::{ReserveCandidateInput, ReserveSelectionInputs};
use crate::{
    OffensiveExecution, OffensiveExploitationPolicy, OffensivePlanCommandResult, OffensivePlanId,
    OffensivePlanRejection, OffensiveReservePolicy,
};

fn staging_watch_radius(execution: &OffensiveExecution) -> u32 {
    // Match the checked local_cells enumeration limit.
    execution
        .posture
        .operational_rules()
        .reserve_staging_radius
        .saturating_add(1)
        .min(16)
}

impl GameState {
    fn reserve_front(&self, plan: &OffensivePlan) -> Option<&crate::FrontComponent> {
        let topology = self.committed_frontage_topology(plan.source)?;
        let primary = topology
            .primary
            .filter(|id| Some(*id) == plan.source_component)?;
        topology.component(primary)
    }

    /// Point notifications need only test membership in the exact same
    /// on-map discs and remaining routes as the retained planner inputs.
    pub(super) fn reserve_staging_wakes_at(
        &self,
        plan: &OffensivePlan,
        cells: &[MicroHexCoord],
    ) -> bool {
        let selected = &plan.execution.reserves.selected;
        if selected.is_empty() {
            return false;
        }
        let front = self.reserve_front(plan);
        let radius = u64::from(staging_watch_radius(&plan.execution));
        cells.iter().any(|cell| {
            self.map.get(*cell).is_some()
                && (front.is_some_and(|c| {
                    c.edges
                        .iter()
                        .any(|e| e.friendly().distance_to(*cell) <= radius)
                }) || selected.iter().any(|id| {
                    self.order(*id)
                        .is_some_and(|o| o.remaining_path().contains(cell))
                }))
        })
    }

    pub(super) fn offensive_reserve_staging_cells(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
    ) -> BTreeSet<MicroHexCoord> {
        if execution.reserves.selected.is_empty() {
            return BTreeSet::new();
        }
        let radius = staging_watch_radius(execution);
        self.reserve_front(plan)
            .into_iter()
            .flat_map(crate::FrontComponent::positions)
            .flat_map(|anchor| super::defensive::local_cells(anchor, radius))
            .chain(execution.reserves.selected.iter().flat_map(|id| {
                self.order(*id)
                    .into_iter()
                    .flat_map(|order| order.remaining_path().iter().copied())
            }))
            .filter(|cell| self.map.get(*cell).is_some())
            .collect()
    }

    pub(crate) fn set_offensive_reserve_policy(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        policy: OffensiveReservePolicy,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        if plan.execution.reserve_policy != policy {
            let source = plan.source;
            let mut execution = plan.execution.clone();
            execution.reserve_policy = policy;
            execution.last_inputs = None;
            self.store_offensive_execution(id, execution);
            self.wake_offensive_source(source);
        }
        OffensivePlanCommandResult::PolicyChanged(id)
    }

    pub(crate) fn set_offensive_exploitation_policy(
        &mut self,
        faction: FactionId,
        id: OffensivePlanId,
        policy: OffensiveExploitationPolicy,
    ) -> OffensivePlanCommandResult {
        let Some(plan) = self.offensive_plan(id) else {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::UnknownPlan);
        };
        if plan.faction != faction {
            return OffensivePlanCommandResult::Rejected(OffensivePlanRejection::WrongFaction);
        }
        if plan.execution.exploitation_policy != policy {
            let source = plan.source;
            let mut execution = plan.execution.clone();
            execution.exploitation_policy = policy;
            execution.last_inputs = None;
            self.store_offensive_execution(id, execution);
            self.wake_offensive_source(source);
        }
        OffensivePlanCommandResult::PolicyChanged(id)
    }

    pub(super) fn has_offensive_manual_override(
        &self,
        plan: OffensivePlanId,
        unit: UnitId,
    ) -> bool {
        self.has_player_order(unit)
            || self.relocation_owner(unit).is_some()
            || self.destination_intents.get(&unit).is_some_and(|intent| {
                intent.status().is_active()
                    && intent.source() != (DestinationIntentSource::OffensivePlan { plan_id: plan })
            })
            || self.orders.get(&unit).is_some_and(|order| {
                order.status().is_active()
                    && matches!(
                        order.source(),
                        MovementPlanSource::Direct | MovementPlanSource::GroupArea
                    )
            })
    }

    pub(super) fn operational_reserve_inputs(
        &self,
        plan: &OffensivePlan,
        execution: &OffensiveExecution,
        planner: &OffensivePlannerInputs,
    ) -> ReserveSelectionInputs {
        let point_primaries = self
            .point_objective_for_plan(plan.id)
            .into_iter()
            .flat_map(|_| self.physical_frontage_observation(plan.source))
            .flat_map(|observation| {
                observation
                    .positions
                    .into_iter()
                    .filter_map(|position| position.primary)
            })
            .collect::<BTreeSet<_>>();
        let cohesive = self.cohesive_tactical_advance(plan);
        let mut lane_strength = BTreeMap::new();
        if cohesive {
            for (p, input) in execution.participants.iter().zip(&planner.units) {
                if input.member
                    && input.organised
                    && !point_primaries.contains(&p.unit_id)
                    && !execution.safety.holds.contains_key(&p.unit_id)
                    && !matches!(
                        p.status,
                        crate::OffensiveParticipantStatus::Failed
                            | crate::OffensiveParticipantStatus::Removed
                    )
                    && !self.has_offensive_manual_override(plan.id, p.unit_id)
                    && let Some(&target) = p.objectives.last()
                {
                    *lane_strength.entry(target).or_insert(0_usize) += 1;
                }
            }
        }
        let edges = self
            .committed_effective_front_line_result(plan.source)
            .and_then(crate::EffectiveFrontLineResult::edges)
            .unwrap_or_default();
        let candidates =
            execution
                .participants
                .iter()
                .zip(&planner.units)
                .map(|(p, input)| {
                    let eligible = !self.coherent_reserve_holds(p.unit_id)
                        && self.reserve_authority_permits(plan.owner, p.unit_id)
                        && input.member
                        && input.organised
                        && !matches!(
                            p.status,
                            crate::OffensiveParticipantStatus::Removed
                                | crate::OffensiveParticipantStatus::Failed
                        )
                        && !self.has_offensive_manual_override(plan.id, p.unit_id);
                    let near_responsibility = input.position.is_some_and(|position| {
                        p.lane.contains(&position)
                            && self.control_at(position)
                                == Some(TerritorialControl::Controlled(plan.faction))
                            && edges
                                .iter()
                                .filter(|edge| p.lane.contains(&edge.friendly()))
                                .any(|edge| {
                                    position.distance_to(edge.friendly())
                                        <= execution
                                            .posture
                                            .operational_rules()
                                            .maximum_reserve_front_distance
                                })
                    });
                    ReserveCandidateInput {
                        unit: p.unit_id,
                        eligible,
                        committed: execution.breakthroughs.is_committed(p.unit_id)
                            || execution.breakthroughs.is_halted(p.unit_id),
                        selectable: eligible
                            && (!cohesive
                                || p.objectives.last().is_none_or(|target| {
                                    lane_strength.get(target).is_some_and(|count| *count > 1)
                                        && input.position != Some(*target)
                                }))
                            && !point_primaries.contains(&p.unit_id)
                            && !execution.safety.holds.contains_key(&p.unit_id)
                            && !execution
                                .local_tasks
                                .active
                                .values()
                                .any(|task| task.participants.contains(&p.unit_id))
                            && !execution.local_tasks.rejoin_cells.contains_key(&p.unit_id)
                            && !execution
                                .breakthroughs
                                .commitments
                                .get(&p.unit_id)
                                .is_some_and(|commitment| {
                                    commitment.state == crate::OffensiveExploitationState::Released
                                })
                            && (near_responsibility
                                || execution.reserves.selected.contains(&p.unit_id))
                            && input.engagement.is_none()
                            && !input.intent.is_some_and(|(_, status)| status.is_active())
                            && (!input.movement.is_some_and(|(_, status)| status.is_active())
                                || execution.reserves.staging.get(&p.unit_id).is_some_and(
                                    |target| {
                                        self.order(p.unit_id).is_some_and(|order| {
                                            order.source()
                                                == (MovementPlanSource::OffensivePlan {
                                                    plan_id: plan.id,
                                                })
                                                && order.destination() == Some(*target)
                                        })
                                    },
                                )),
                        position: input.position,
                    }
                })
                .collect::<Vec<_>>();
        ReserveSelectionInputs {
            policy: execution.reserve_policy,
            posture: execution.posture,
            generation: planner.source_generation,
            candidates,
        }
    }

    pub(super) fn refresh_operational_reserves(
        &self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        planner: &OffensivePlannerInputs,
    ) {
        // Keep the explicit V2 baseline free of reserve selection work.
        if execution.reserve_policy == OffensiveReservePolicy::None
            && execution.reserves.selected.is_empty()
        {
            if execution.reserves.target != 0 {
                execution.reserves.target = 0;
                execution.reserves.revision = execution.reserves.revision.saturating_add(1);
            }
            execution.reserves.last_inputs = None;
            return;
        }
        let inputs = self.operational_reserve_inputs(plan, execution, planner);
        if execution.reserves.last_inputs.as_ref() == Some(&inputs) {
            return;
        }
        self.record_work(crate::WorkMetric::OffensiveReserveSelections, 1);
        let target = execution.reserve_policy.target_count(
            execution.posture,
            inputs.candidates.iter().filter(|c| c.eligible).count(),
        );
        let previous = execution.reserves.selected.clone();
        let mut selected = inputs
            .candidates
            .iter()
            .filter(|c| c.eligible && c.committed && previous.contains(&c.unit))
            .map(|c| c.unit)
            .collect::<BTreeSet<_>>();
        // A reserve selection may not exhaust an admitted tactical axis.
        // Count all retained eligible members once, then debit each withheld
        // Battalion as part of the existing deterministic selection.
        let mut lane_by_unit = BTreeMap::new();
        let mut lane_room = BTreeMap::new();
        if self.cohesive_tactical_advance(plan) {
            for (p, c) in execution.participants.iter().zip(&inputs.candidates) {
                if c.eligible
                    && (c.selectable || c.committed)
                    && let Some(&cell) = p.objectives.last()
                {
                    lane_by_unit.insert(p.unit_id, cell);
                    if !selected.contains(&p.unit_id) {
                        *lane_room.entry(cell).or_insert(0_usize) += 1;
                    }
                }
            }
        }
        let mut may_withhold = |id| {
            lane_by_unit.get(&id).is_none_or(|cell| {
                let count = lane_room.entry(*cell).or_default();
                if *count <= 1 {
                    false
                } else {
                    *count -= 1;
                    true
                }
            })
        };
        for c in inputs
            .candidates
            .iter()
            .filter(|c| c.selectable && previous.contains(&c.unit))
        {
            if selected.len() >= target {
                break;
            }
            if !selected.contains(&c.unit) && may_withhold(c.unit) {
                selected.insert(c.unit);
            }
        }
        // Readiness is considered only when a material vacancy is filled. Tiny
        // numerical differences never displace a retained valid reserve.
        let mut additions = inputs
            .candidates
            .iter()
            .enumerate()
            .filter(|(_, c)| c.selectable && !selected.contains(&c.unit))
            .map(|(index, c)| {
                let unit = self.unit(c.unit);
                let readiness = unit.map_or(0, |unit| {
                    u32::from(unit.organisation().value()) * 100
                        / u32::from(unit.maximum_organisation().value()).max(1)
                });
                // Among equally ready new candidates keep scouts forward.
                // Prefer a mobile response on the participant's own terrain.
                // The profile is immutable and position is already a planner input.
                let response = unit.map(|unit| {
                    let screen = unit
                        .battalion_definition()
                        .is_some_and(|definition| definition.observation_radius != 0);
                    let relative_time = self.map.get(unit.position()).map(|tile| {
                        let terrain = tile.terrain();
                        let foot =
                            MovementProfile::ProvisionalGround.terrain_entry_duration(terrain);
                        unit.movement_profile()
                            .terrain_entry_duration(terrain)
                            .value()
                            * 100
                            / foot.value()
                    });
                    (screen, relative_time)
                });
                (std::cmp::Reverse(readiness), response, index, c.unit)
            })
            .collect::<Vec<_>>();
        additions.sort_unstable();
        for (_, _, _, unit) in additions {
            if selected.len() >= target {
                break;
            }
            if may_withhold(unit) {
                selected.insert(unit);
            }
        }
        if execution.reserves.selected != selected || execution.reserves.target != target {
            execution.reserves.selected = selected;
            execution.reserves.target = target;
            execution.reserves.revision = execution.reserves.revision.saturating_add(1);
        }
        execution
            .reserves
            .staging
            .retain(|unit, _| execution.reserves.selected.contains(unit));
        execution.reserves.last_inputs = Some(inputs);
    }

    /// A reserve's supporting position follows its current local source sector.
    /// This never creates contact intents or consumes an exploitation depth budget.
    pub(super) fn stage_offensive_reserves(
        &mut self,
        plan: &OffensivePlan,
        execution: &mut OffensiveExecution,
        protected: &BTreeSet<UnitId>,
    ) -> BTreeSet<UnitId> {
        let mut handled = BTreeSet::new();
        let rules = execution.posture.operational_rules();
        let topology = self.committed_frontage_topology(plan.source).cloned();
        let edges = topology
            .as_ref()
            .and_then(|topology| {
                topology
                    .primary
                    .filter(|id| Some(*id) == plan.source_component)
                    .and_then(|id| topology.component(id))
            })
            .map(|component| component.edges.clone())
            .unwrap_or_default();
        for participant in &mut execution.participants {
            let id = participant.unit_id;
            if !execution.reserves.selected.contains(&id)
                || protected.contains(&id)
                || execution.breakthroughs.is_committed(id)
                || execution.breakthroughs.is_halted(id)
                || self.has_offensive_manual_override(plan.id, id)
                || self.engagement_for_unit(id).is_some()
                || !self.offensive_ready(id, execution.posture)
                || matches!(
                    participant.status,
                    crate::OffensiveParticipantStatus::Failed
                        | crate::OffensiveParticipantStatus::Removed
                )
            {
                continue;
            }
            let Some(unit) = self.unit(id) else { continue };
            let position = unit.position();
            let sector = topology.as_ref().and_then(|topology| {
                topology.sectors.iter().find(|sector| {
                    sector.formation == participant.responsibility
                        && Some(sector.component) == plan.source_component
                })
            });
            let edges = edges
                .iter()
                .filter(|edge| {
                    sector.is_none_or(|sector| sector.positions.contains(&edge.friendly()))
                })
                .collect::<Vec<_>>();
            let nearest = edges
                .iter()
                .map(|edge| edge.friendly().distance_to(participant.source_anchor))
                .min();
            let local = edges
                .iter()
                .filter(|edge| {
                    participant.lane.contains(&edge.friendly())
                        || Some(edge.friendly().distance_to(participant.source_anchor)) == nearest
                })
                .collect::<Vec<_>>();
            let rear = |cell: MicroHexCoord| {
                self.control_at(cell) == Some(TerritorialControl::Controlled(plan.faction))
                    && self.map.get(cell).is_some_and(|tile| tile.is_traversable())
                    && !self.coordinate_has_hostile_occupant_for(id, cell)
                    && local
                        .iter()
                        .map(|edge| cell.distance_to(edge.friendly()))
                        .min()
                        .is_some_and(|distance| {
                            distance > 0 && distance <= rules.maximum_reserve_front_distance
                        })
                    && local
                        .iter()
                        .map(|edge| cell.distance_to(edge.friendly()))
                        .min()
                        < local
                            .iter()
                            .map(|edge| cell.distance_to(edge.opposing()))
                            .min()
                    && cell.checked_neighbours().is_some_and(|neighbours| {
                        neighbours.iter().all(|neighbour| {
                            self.control_at(*neighbour).is_none_or(|control| {
                                control == TerritorialControl::Controlled(plan.faction)
                            })
                        })
                    })
            };
            let retained = execution
                .reserves
                .staging
                .get(&id)
                .copied()
                .filter(|cell| rear(*cell) && self.blocking_occupant_for(id, *cell).is_none());
            let owned_active = self.order(id).is_some_and(|order| {
                order.status().is_active()
                    && order.status() != OrderStatus::Blocked
                    && order.source() == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                    && order.destination() == retained
                    && order.remaining_path().iter().all(|cell| {
                        *cell == position
                            || self.control_at(*cell)
                                == Some(TerritorialControl::Controlled(plan.faction))
                    })
            });
            let mut destination = None;
            if owned_active {
                destination = retained;
            } else if rear(position) && retained.is_none_or(|target| target == position) {
                if self.order(id).is_some_and(|order| {
                    order.status().is_active()
                        && order.source()
                            == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                        && execution.reserves.staging.contains_key(&id)
                }) {
                    self.clear_order_for_engagement(id);
                }
                destination = Some(position);
            } else {
                let mut candidates = local
                    .iter()
                    .flat_map(|edge| {
                        super::defensive::local_cells(edge.friendly(), rules.reserve_staging_radius)
                    })
                    .filter(|cell| rear(*cell) && self.blocking_occupant_for(id, *cell).is_none())
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|cell| {
                    (Some(*cell) != retained, position.distance_to(*cell), *cell)
                });
                candidates.dedup();
                for target in candidates
                    .into_iter()
                    .take(crate::DefensivePosture::default().rules().candidate_limit)
                {
                    self.record_work(crate::WorkMetric::OffensivePathRequests, 1);
                    let Ok(RoutePlan::Found(route)) = crate::movement::plan_friendly_route_from(
                        self,
                        id,
                        position,
                        target,
                        TravelTicks::new(u64::from(
                            crate::DefensivePosture::default()
                                .rules()
                                .route_horizon_ticks,
                        )),
                    ) else {
                        continue;
                    };
                    let revision = self
                        .order(id)
                        .map_or(1, |order| order.revision().saturating_add(1));
                    self.orders.insert(
                        id,
                        MovementOrder::new(
                            id,
                            target,
                            route,
                            self.clock.elapsed(),
                            revision,
                            UnitEntryCause::FrontlineDeployment,
                            MovementPlanSource::OffensivePlan { plan_id: plan.id },
                        ),
                    );
                    self.synchronize_movement_order_index(id);
                    self.recovery_candidates.remove(&id);
                    destination = Some(target);
                    break;
                }
            }
            if let Some(destination) = destination {
                if execution.reserves.staging.insert(id, destination) != Some(destination) {
                    execution.reserves.revision = execution.reserves.revision.saturating_add(1);
                }
            } else {
                if self.orders.get(&id).is_some_and(|order| {
                    order.status().is_active()
                        && order.source()
                            == (MovementPlanSource::OffensivePlan { plan_id: plan.id })
                        && execution.reserves.staging.contains_key(&id)
                }) {
                    self.clear_order_for_engagement(id);
                }
                execution.reserves.staging.remove(&id);
            }
            participant.decision = crate::OffensiveLocalDecision {
                role: crate::OffensiveLocalRole::Reserve,
                reason: crate::OffensiveDecisionReason::OperationalReserve,
                ..Default::default()
            };
            participant.status = crate::OffensiveParticipantStatus::Stalled;
            handled.insert(id);
        }
        handled
    }
}
