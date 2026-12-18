//! Parent-owned rear-position execution through ordinary friendly movement.
use super::defensive::local_cells;
use super::*;
use crate::fallback::*;

impl GameState {
    pub fn fallback_plan(&self, id: FallbackPlanId) -> Option<&FallbackPlan> {
        self.fallback.records.get(&id)
    }
    pub fn fallback_for_source(&self, source: FrontLineOrderId) -> Option<&FallbackPlan> {
        self.fallback
            .by_source
            .get(&source)
            .and_then(|id| self.fallback_plan(*id))
    }
    pub fn fallback_plans(&self) -> impl Iterator<Item = &FallbackPlan> {
        self.fallback.records.values()
    }

    /// Explicit player objectives reserve their source even before Execute.
    pub(super) fn player_offensive_reserves(&self, source: FrontLineOrderId) -> bool {
        self.offensive_plan_for_source(source).is_some_and(|p| {
            p.participant_scope.is_none()
                && p.execution.phase != crate::OffensiveExecutionPhase::Completed
        })
    }
    pub(super) fn fallback_holds_unit(&self, source: FrontLineOrderId, unit: UnitId) -> bool {
        self.fallback_for_source(source).is_some_and(|p| {
            p.phase.holds_responsibility()
                // Completion retains rear responsibility even for a participant
                // released from withdrawal execution by an earlier manual order.
                // Ordinary defence may reuse it; forward deployment must not
                // silently resurrect the superseded contact-position intent.
                && (!p.released.contains(&unit) || p.phase == FallbackPhase::Complete)
                && p.segments.iter().any(|s| s.targets.contains_key(&unit))
        })
    }

    fn fallback_proposal(
        &self,
        faction: FactionId,
        owner: FormationId,
        source: FrontLineOrderId,
        cells: &[MicroHexCoord],
    ) -> Result<(Vec<FallbackSegment>, Vec<FrontLineEdge>), FallbackReason> {
        if self
            .offensive_source_eligibility(source, faction)
            .map_err(|_| FallbackReason::SourceUnavailable)?
            != owner
        {
            return Err(FallbackReason::OwnerRequired);
        }
        let topology = self
            .committed_frontage_topology(source)
            .filter(|t| t.unresolved.is_none())
            .ok_or(FallbackReason::SourceUnavailable)?;
        // Secondary containment must never be stripped to support a primary withdrawal.
        let primary = topology
            .primary_component()
            .filter(|_| topology.components.len() == 1)
            .ok_or(FallbackReason::TopologyChanged)?;
        let rules = crate::DefensivePosture::Balanced.rules();
        if cells.len() < 2
            || cells.len() > rules.fallback_maximum_cells
            || cells.iter().collect::<BTreeSet<_>>().len() != cells.len()
            || cells.windows(2).any(|w| w[0].distance_to(w[1]) != 1)
            || cells.iter().any(|c| {
                self.control_at(*c) != Some(TerritorialControl::Controlled(faction))
                    || !self.map.get(*c).is_some_and(|t| t.is_traversable())
            })
        {
            return Err(FallbackReason::InvalidLine);
        }
        let old = primary.positions();
        let mut facing = Vec::new();
        for &cell in cells {
            let edge = primary
                .edges
                .iter()
                .min_by_key(|e| (e.friendly().distance_to(cell), e.friendly()))
                .ok_or(FallbackReason::InvalidLine)?;
            if old.contains(&cell)
                || cell.distance_to(edge.friendly()) > 32
                || cell.distance_to(edge.friendly()) >= cell.distance_to(edge.opposing())
            {
                return Err(FallbackReason::InvalidLine);
            }
            let opposite = MicroHexCoord::new(
                cell.q()
                    .checked_add(edge.opposing().q() - edge.friendly().q())
                    .ok_or(FallbackReason::InvalidLine)?,
                cell.r()
                    .checked_add(edge.opposing().r() - edge.friendly().r())
                    .ok_or(FallbackReason::InvalidLine)?,
            );
            facing.push(FrontLineEdge::new(cell, opposite, edge.direction()));
        }
        for &cell in cells {
            if let Some(reason) = self.fallback_cell_reason(faction, &facing, cell) {
                return Err(reason);
            }
        }
        let line = self
            .front_line_order(source)
            .ok_or(FallbackReason::SourceUnavailable)?;
        let participants = line
            .deployment()
            .unit_ids()
            .iter()
            .copied()
            .filter(|id| self.front_line_assignment_by_unit.get(id) == Some(&source))
            .collect::<BTreeSet<_>>();
        let mut groups = Vec::<(FormationId, Vec<UnitId>)>::new();
        let mut assigned = BTreeSet::new();
        for child in self
            .oob
            .effective_children(owner, self.clock.elapsed())
            .into_iter()
            .filter(|c| c.unit().is_none())
        {
            let units = self
                .effective_operational_manoeuvre_battalion_ids(child.id())
                .into_iter()
                .filter(|id| participants.contains(id))
                .collect::<Vec<_>>();
            if !units.is_empty() {
                assigned.extend(units.iter().copied());
                groups.push((child.id(), units));
            }
        }
        let remaining = participants
            .difference(&assigned)
            .copied()
            .collect::<Vec<_>>();
        if !remaining.is_empty() {
            groups.push((owner, remaining));
        }
        if groups.is_empty()
            || cells.len() < groups.len()
            || cells.len() > participants.len()
            || groups.iter().any(|(_, ids)| ids.len() < 2)
        {
            return Err(FallbackReason::InsufficientCoverage);
        }
        let frontage_index = |id: &UnitId| {
            self.unit(*id)
                .and_then(|u| {
                    old.iter()
                        .enumerate()
                        .min_by_key(|(_, c)| (u.position().distance_to(**c), **c))
                        .map(|(index, _)| index)
                })
                .unwrap_or(usize::MAX)
        };
        for (_, units) in &mut groups {
            units.sort_by_key(|id| (frontage_index(id), *id));
        }
        groups.sort_by_key(|(id, units)| {
            (
                units.iter().map(frontage_index).min().unwrap_or(usize::MAX),
                *id,
            )
        });
        // Reverse the authored chain if its endpoints oppose the existing ordering.
        let mut ordered = cells.to_vec();
        if let (Some(first), Some(last), Some(a), Some(b)) =
            (old.first(), old.last(), ordered.first(), ordered.last())
            && first.distance_to(*a) + last.distance_to(*b)
                > first.distance_to(*b) + last.distance_to(*a)
        {
            ordered.reverse();
        }
        let mut cursor = 0;
        let mut remaining_units = participants.len();
        let group_count = groups.len();
        let mut segments = Vec::new();
        for (index, (formation, units)) in groups.into_iter().enumerate() {
            let remaining_cells = ordered.len() - cursor;
            let count = (remaining_cells * units.len() / remaining_units)
                .max(1)
                .min(remaining_cells - (group_count - index - 1))
                .min(units.len());
            let segment_cells = ordered[cursor..cursor + count].to_vec();
            let targets = units
                .iter()
                .enumerate()
                .map(|(i, id)| (*id, segment_cells[i * count / units.len()]))
                .collect();
            segments.push(FallbackSegment {
                formation,
                component: primary.id,
                cells: segment_cells,
                participants: units.clone(),
                targets,
                established: BTreeSet::new(),
                moving: None,
                compromised: None,
            });
            cursor += count;
            remaining_units -= units.len();
        }
        if cursor != ordered.len() {
            return Err(FallbackReason::InsufficientCoverage);
        }
        Ok((segments, facing))
    }

    pub(super) fn create_fallback(
        &mut self,
        faction: FactionId,
        owner: FormationId,
        source: FrontLineOrderId,
        cells: &[MicroHexCoord],
        automatic: bool,
    ) -> FallbackCommandResult {
        if self.fallback_for_source(source).is_some_and(|p| {
            !matches!(
                p.phase,
                FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
            )
        }) {
            return FallbackCommandResult::Rejected(FallbackReason::ExistingPlan);
        }
        let (segments, facing) = match self.fallback_proposal(faction, owner, source, cells) {
            Ok(p) => p,
            Err(e) => return FallbackCommandResult::Rejected(e),
        };
        if automatic {
            for segment in &segments {
                for (&id, &target) in &segment.targets {
                    let Some(unit) = self.unit(id) else {
                        return FallbackCommandResult::Rejected(
                            FallbackReason::InsufficientCoverage,
                        );
                    };
                    if self.defensive_manual(id)
                        || !unit.is_organised_combat_unit()
                        || self.engagement_for_unit(id).is_some()
                    {
                        return FallbackCommandResult::Rejected(
                            FallbackReason::InsufficientCoverage,
                        );
                    }
                    self.record_work(crate::WorkMetric::FallbackRoutes, 1);
                    if !matches!(
                        crate::movement::plan_friendly_route_from(
                            self,
                            id,
                            unit.position(),
                            target,
                            TravelTicks::new(
                                crate::DefensivePosture::Balanced
                                    .rules()
                                    .fallback_route_ticks
                            )
                        ),
                        Ok(RoutePlan::Found(_))
                    ) {
                        return FallbackCommandResult::Rejected(FallbackReason::NoFriendlyRoute);
                    }
                }
            }
        }
        let Some(next) = self.fallback.next_id.checked_add(1) else {
            return FallbackCommandResult::Rejected(FallbackReason::IdExhausted);
        };
        self.fallback.next_id = next;
        let id = FallbackPlanId(next);
        self.record_work(
            crate::WorkMetric::FallbackResponsibilities,
            segments.len() as u64,
        );
        let plan = FallbackPlan {
            id,
            source,
            owner,
            faction,
            automatic,
            predecessor: None,
            successor: None,
            cells: cells.to_vec(),
            facing,
            segments,
            phase: FallbackPhase::Planned,
            reason: None,
            revision: 1,
            created_at: self.clock.elapsed().value(),
            released: BTreeSet::new(),
            last_inputs: None,
        };
        self.fallback.records.insert(id, plan);
        self.fallback.by_source.insert(source, id);
        self.fallback.pending.insert(id);
        FallbackCommandResult::Created(id)
    }

    /// Validate the complete successor before retiring any old ownership.
    pub(super) fn supersede_fallback(
        &mut self,
        faction: FactionId,
        id: FallbackPlanId,
        cells: &[MicroHexCoord],
    ) -> FallbackCommandResult {
        let Some(mut previous) = self.fallback_plan(id).cloned() else {
            return FallbackCommandResult::Rejected(FallbackReason::UnknownPlan);
        };
        if previous.faction != faction {
            return FallbackCommandResult::Rejected(FallbackReason::WrongFaction);
        }
        if matches!(
            previous.phase,
            FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
        ) || self.fallback.by_source.get(&previous.source) != Some(&id)
        {
            return FallbackCommandResult::Rejected(FallbackReason::InvalidTransition);
        }
        let (segments, facing) =
            match self.fallback_proposal(faction, previous.owner, previous.source, cells) {
                Ok(proposal) => proposal,
                Err(reason) => return FallbackCommandResult::Rejected(reason),
            };
        let Some(next) = self.fallback.next_id.checked_add(1) else {
            return FallbackCommandResult::Rejected(FallbackReason::IdExhausted);
        };
        let successor = FallbackPlanId(next);
        let released = segments
            .iter()
            .flat_map(|s| &s.participants)
            .copied()
            .filter(|unit| previous.released.contains(unit) || self.defensive_manual(*unit))
            .collect();
        let plan = FallbackPlan {
            id: successor,
            source: previous.source,
            owner: previous.owner,
            faction,
            automatic: false,
            predecessor: Some(id),
            successor: None,
            cells: cells.to_vec(),
            facing,
            segments,
            phase: if previous.phase == FallbackPhase::Planned {
                FallbackPhase::Planned
            } else {
                FallbackPhase::Preparing
            },
            reason: None,
            revision: 1,
            created_at: self.clock.elapsed().value(),
            released,
            last_inputs: None,
        };
        self.clear_fallback_movements(&previous);
        previous.phase = FallbackPhase::Superseded;
        previous.successor = Some(successor);
        previous.revision = previous.revision.saturating_add(1);
        previous.last_inputs = None;
        for segment in &mut previous.segments {
            segment.moving = None;
        }
        self.fallback.next_id = next;
        self.fallback.pending.remove(&id);
        self.fallback.watched.retain(|_, ids| {
            ids.remove(&id);
            !ids.is_empty()
        });
        self.fallback.records.insert(id, previous.clone());
        self.fallback.records.insert(successor, plan.clone());
        self.fallback.by_source.insert(plan.source, successor);
        self.fallback.pending.insert(successor);
        self.record_work(
            crate::WorkMetric::FallbackResponsibilities,
            plan.segments.len() as u64,
        );
        self.mark_front_line_pending(plan.source, FrontLineReconcileRequest::full());
        self.wake_fallback_headquarters(&plan);
        for unit in previous.segments.iter().flat_map(|s| &s.participants) {
            self.request_operational_reintegration(*unit);
        }
        FallbackCommandResult::Created(successor)
    }

    pub(super) fn edit_fallback(
        &mut self,
        faction: FactionId,
        id: FallbackPlanId,
        cells: &[MicroHexCoord],
    ) -> FallbackCommandResult {
        let Some(plan) = self.fallback_plan(id).cloned() else {
            return FallbackCommandResult::Rejected(FallbackReason::UnknownPlan);
        };
        if plan.faction != faction {
            return FallbackCommandResult::Rejected(FallbackReason::WrongFaction);
        }
        // Execution snapshots cannot acquire attachments through an edit.
        if plan.phase != FallbackPhase::Planned {
            return FallbackCommandResult::Rejected(FallbackReason::InvalidTransition);
        }
        let (segments, facing) =
            match self.fallback_proposal(faction, plan.owner, plan.source, cells) {
                Ok(p) => p,
                Err(e) => return FallbackCommandResult::Rejected(e),
            };
        if segments
            .iter()
            .flat_map(|s| &s.participants)
            .collect::<BTreeSet<_>>()
            != plan
                .segments
                .iter()
                .flat_map(|s| &s.participants)
                .collect::<BTreeSet<_>>()
        {
            return FallbackCommandResult::Rejected(FallbackReason::MembershipChanged);
        }
        if let Some(record) = self.fallback.records.get_mut(&id) {
            record.cells = cells.to_vec();
            record.segments = segments;
            record.facing = facing;
            record.revision = record.revision.saturating_add(1);
            record.last_inputs = None;
        }
        self.fallback.pending.insert(id);
        FallbackCommandResult::Updated(id)
    }

    pub(super) fn set_fallback_execution(
        &mut self,
        faction: FactionId,
        id: FallbackPlanId,
        action: FallbackAction,
    ) -> FallbackCommandResult {
        let Some(mut plan) = self.fallback_plan(id).cloned() else {
            return FallbackCommandResult::Rejected(FallbackReason::UnknownPlan);
        };
        if plan.faction != faction {
            return FallbackCommandResult::Rejected(FallbackReason::WrongFaction);
        }
        if matches!(action, FallbackAction::Execute | FallbackAction::Resume)
            && let Some(reason) = self.validate_fallback_destinations(&mut plan)
        {
            return FallbackCommandResult::Rejected(reason);
        }
        match action {
            FallbackAction::Cancel
                if !matches!(
                    plan.phase,
                    FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
                ) =>
            {
                self.clear_fallback_movements(&plan);
                plan.phase = FallbackPhase::Cancelled;
                for unit in plan.segments.iter().flat_map(|s| &s.participants) {
                    self.request_operational_reintegration(*unit);
                }
            }
            FallbackAction::Execute if plan.phase == FallbackPhase::Planned => {
                plan.phase = FallbackPhase::Preparing;
            }
            FallbackAction::Resume if plan.phase == FallbackPhase::Suspended => {
                plan.phase = FallbackPhase::Preparing;
                for segment in &mut plan.segments {
                    segment.moving = None;
                }
            }
            _ => return FallbackCommandResult::Rejected(FallbackReason::InvalidTransition),
        }
        self.invalidate_command_destinations();
        if matches!(action, FallbackAction::Execute | FallbackAction::Resume) {
            // Only owned defensive contacts are retired. Player plans remain intact.
            let contacts = self
                .defensive_operation(plan.source)
                .map(|r| {
                    r.responses
                        .values()
                        .filter_map(|r| r.offensive_plan)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            for contact in contacts {
                if self
                    .offensive_plan(contact)
                    .is_some_and(|p| p.participant_scope.is_some())
                {
                    self.delete_offensive_plan(plan.faction, contact);
                }
            }
            if let Some(record) = self.defensive.records.get_mut(&plan.source) {
                for id in &record.active_responses {
                    if let Some(response) = record.responses.get_mut(id) {
                        response.status = crate::DefensiveResponseStatus::Cancelled;
                    }
                }
                record.active_responses.clear();
                record.missions.clear();
            }
            for unit in plan.segments.iter().flat_map(|s| &s.participants) {
                self.clear_defensive_movement(plan.source, *unit);
            }
        }
        plan.reason = None;
        plan.last_inputs = None;
        plan.revision = plan.revision.saturating_add(1);
        self.fallback.records.insert(id, plan.clone());
        self.fallback.pending.insert(id);
        self.mark_front_line_pending(plan.source, FrontLineReconcileRequest::full());
        self.wake_fallback_headquarters(&plan);
        FallbackCommandResult::Updated(id)
    }

    pub(super) fn cancel_source_fallback(&mut self, source: FrontLineOrderId) {
        if let Some(plan) = self.fallback_for_source(source).cloned() {
            self.set_fallback_execution(plan.faction, plan.id, FallbackAction::Cancel);
        }
    }
    fn clear_fallback_movements(&mut self, plan: &FallbackPlan) {
        for unit in plan.segments.iter().flat_map(|s| &s.participants) {
            if self.orders.get(unit).is_some_and(|o| {
                o.source() == (MovementPlanSource::Fallback { plan_id: plan.id })
                    && o.status().is_active()
            }) {
                self.clear_order_for_engagement(*unit);
                self.request_operational_reintegration(*unit);
            }
        }
    }
    fn wake_fallback_headquarters(&mut self, plan: &FallbackPlan) {
        self.pending_headquarters_positioning.insert(plan.owner);
        self.pending_headquarters_positioning
            .extend(plan.segments.iter().map(|s| s.formation));
    }
    pub(super) fn fallback_headquarters_responsibility(
        &self,
        source: FrontLineOrderId,
        formation: FormationId,
    ) -> Option<(u64, Vec<FrontLineEdge>)> {
        let plan = self
            .fallback_for_source(source)
            .filter(|p| p.phase.holds_responsibility())?;
        let cells = plan
            .segments
            .iter()
            .filter(|s| formation == plan.owner || formation == s.formation)
            .flat_map(|s| s.established.iter().filter_map(|id| s.targets.get(id)))
            .copied()
            .collect::<BTreeSet<_>>();
        if cells.is_empty() {
            return None;
        }
        Some((
            plan.id
                .0
                .wrapping_mul(1_000_003)
                .wrapping_add(plan.revision),
            plan.facing
                .iter()
                .filter(|e| cells.contains(&e.friendly()))
                .copied()
                .collect(),
        ))
    }
    pub(super) fn wake_fallback_at(&mut self, cells: &[MicroHexCoord]) {
        let affected = cells
            .iter()
            .filter_map(|cell| self.fallback.watched.get(cell))
            .flat_map(|ids| ids.iter().copied())
            .collect::<BTreeSet<_>>();
        self.fallback.pending.extend(&affected);
        for id in affected {
            // Only inspect published control/occupancy. Some callers also notify
            // before a mutation; those calls cannot manufacture future facts.
            let compromised = self.fallback_plan(id).is_some_and(|plan| {
                plan.phase.holds_responsibility()
                    && plan.phase != FallbackPhase::Suspended
                    && plan.cells.iter().any(|target| {
                        cells
                            .iter()
                            .any(|changed| changed.distance_to(*target) <= 1)
                            && self.fallback_destination_reason(plan, *target).is_some()
                    })
            });
            if !compromised {
                continue;
            }
            let Some(mut plan) = self.fallback_plan(id).cloned() else {
                continue;
            };
            let Some(reason) = self.validate_fallback_destinations(&mut plan) else {
                continue;
            };
            // Captures can occur inside the movement pass after planning. Stop
            // later movers immediately; routing/replanning stays in pending work.
            plan.phase = FallbackPhase::Suspended;
            plan.reason = Some(reason);
            plan.revision = plan.revision.saturating_add(1);
            plan.last_inputs = None;
            self.clear_fallback_movements(&plan);
            self.wake_fallback_headquarters(&plan);
            self.defensive.pending.insert(plan.source);
            self.fallback.records.insert(id, plan);
        }
    }
    fn fallback_inputs(&self, plan: &FallbackPlan) -> FallbackInputs {
        let ids = plan
            .segments
            .iter()
            .flat_map(|s| &s.participants)
            .copied()
            .collect::<BTreeSet<_>>();
        let cells = plan
            .cells
            .iter()
            .flat_map(|c| local_cells(*c, 1))
            .chain(
                ids.iter()
                    .filter_map(|id| self.unit(*id))
                    .flat_map(|u| local_cells(u.position(), 1)),
            )
            .chain(
                ids.iter()
                    .filter_map(|id| self.orders.get(id))
                    .filter(|order| {
                        order.source() == (MovementPlanSource::Fallback { plan_id: plan.id })
                            && order.status().is_active()
                    })
                    .flat_map(|order| order.remaining_path().iter().copied()),
            )
            .collect::<BTreeSet<_>>();
        FallbackInputs {
            cells: cells
                .into_iter()
                .map(|c| (c, self.control_at(c), self.occupants_at(c).to_vec()))
                .collect(),
            movement_rules: self.movement_rule_revision,
            units: ids
                .iter()
                .map(|id| FallbackUnitInput {
                    id: *id,
                    position: self.unit(*id).map(Unit::position),
                    organised: self.unit(*id).is_some_and(Unit::is_organised_combat_unit),
                    manual: self.defensive_manual(*id),
                    engagement: self.engagement_for_unit(*id),
                    profile: self.unit(*id).map(Unit::movement_profile),
                    stack_cost: self.unit(*id).map(|u| u.stack_cost().value()),
                })
                .collect(),
            orders: ids
                .iter()
                .map(|id| (*id, self.orders.get(id).map(|o| (o.revision(), o.status()))))
                .collect(),
            membership: self.operational_membership_revision,
            oob_revision: self.oob_structure_revision(),
            topology: self
                .committed_frontage_topology(plan.source)
                .map(|t| (t.generation, t.responsibility_revision)),
            offensive: self.player_offensive_reserves(plan.source),
        }
    }

    fn fallback_hostile_occupant(&self, faction: FactionId, cell: MicroHexCoord) -> bool {
        self.occupants_at(cell).iter().any(|id| {
            self.unit(*id)
                .is_some_and(|unit| unit.is_on_map() && unit.faction() != faction)
        })
    }

    fn fallback_destination_reason(
        &self,
        plan: &FallbackPlan,
        cell: MicroHexCoord,
    ) -> Option<FallbackReason> {
        self.fallback_cell_reason(plan.faction, &plan.facing, cell)
    }

    fn fallback_cell_reason(
        &self,
        faction: FactionId,
        facing: &[FrontLineEdge],
        cell: MicroHexCoord,
    ) -> Option<FallbackReason> {
        if self.control_at(cell) != Some(TerritorialControl::Controlled(faction)) {
            return Some(FallbackReason::DestinationLost);
        }
        if self.fallback_hostile_occupant(faction, cell)
            || !self.map.get(cell).is_some_and(|tile| tile.is_traversable())
        {
            return Some(FallbackReason::DestinationCompromised);
        }
        // A hostile neighbour on the original forward face is legitimate contact.
        // Hostile presence on the rear half means contact has overtaken this intent.
        if let Some(facing) = facing.iter().find(|edge| edge.friendly() == cell)
            && local_cells(cell, 1).into_iter().filter(|near| near.distance_to(cell) == 1 && near.distance_to(facing.opposing()) == 2)
                .any(|near| self.control_at(near).is_some_and(|control| matches!(control, TerritorialControl::Controlled(owner) if owner != faction)) || self.fallback_hostile_occupant(faction, near)) {
            return Some(FallbackReason::EnemyReachedLine);
        }
        None
    }

    fn validate_fallback_destinations(&self, plan: &mut FallbackPlan) -> Option<FallbackReason> {
        let reasons = plan
            .segments
            .iter()
            .map(|segment| {
                segment
                    .cells
                    .iter()
                    .find_map(|cell| self.fallback_destination_reason(plan, *cell))
            })
            .collect::<Vec<_>>();
        for (segment, reason) in plan.segments.iter_mut().zip(&reasons) {
            if reason.is_some()
                || plan.phase != FallbackPhase::Suspended
                || segment.compromised != Some(FallbackReason::RouteLost)
            {
                segment.compromised = *reason;
            }
        }
        reasons.into_iter().flatten().next()
    }

    fn fallback_block(&self, plan: &FallbackPlan) -> Option<FallbackReason> {
        if self.offensive_source_eligibility(plan.source, plan.faction) != Ok(plan.owner) {
            return Some(FallbackReason::SourceUnavailable);
        }
        if self.player_offensive_reserves(plan.source) {
            return Some(FallbackReason::PlayerOffensivePlan);
        }
        let Some(topology) = self
            .committed_frontage_topology(plan.source)
            .filter(|t| t.unresolved.is_none() && t.components.len() == 1)
        else {
            return Some(FallbackReason::TopologyChanged);
        };
        if plan.segments.iter().any(|s| {
            super::defensive::migrated_component(topology, s.component, s.cells[0]).is_none()
        }) {
            return Some(FallbackReason::TopologyChanged);
        }
        for segment in &plan.segments {
            let members = self.effective_operational_manoeuvre_battalion_ids(segment.formation);
            if segment.participants.iter().any(|id| {
                !members.contains(id)
                    || self.front_line_assignment_by_unit.get(id) != Some(&plan.source)
            }) {
                return Some(FallbackReason::MembershipChanged);
            }
        }
        None
    }

    pub(super) fn process_fallback_plans(&mut self) -> Vec<UnitId> {
        let pending = std::mem::take(&mut self.fallback.pending);
        let mut changed = Vec::new();
        for id in pending {
            let Some(mut plan) = self.fallback_plan(id).cloned() else {
                continue;
            };
            if matches!(
                plan.phase,
                FallbackPhase::Cancelled | FallbackPhase::Failed | FallbackPhase::Superseded
            ) {
                self.fallback.watched.retain(|_, ids| {
                    ids.remove(&id);
                    !ids.is_empty()
                });
                continue;
            }
            let input = self.fallback_inputs(&plan);
            if plan.last_inputs.as_ref() == Some(&input) {
                continue;
            }
            self.record_work(crate::WorkMetric::FallbackReconsiderations, 1);
            let before = plan.clone();
            let destination_reason = self.validate_fallback_destinations(&mut plan);
            if let Some(reason) = destination_reason.or_else(|| {
                (plan.phase != FallbackPhase::Planned)
                    .then(|| self.fallback_block(&plan))
                    .flatten()
            }) {
                if plan.phase != FallbackPhase::Planned {
                    plan.phase = FallbackPhase::Suspended;
                    self.clear_fallback_movements(&plan);
                }
                plan.reason = Some(reason);
            } else if !matches!(
                plan.phase,
                FallbackPhase::Suspended | FallbackPhase::Planned
            ) {
                self.advance_fallback(&mut plan);
            } else if plan.phase == FallbackPhase::Planned {
                plan.reason = None;
            }
            plan.last_inputs = Some(self.fallback_inputs(&plan));
            self.fallback.watched.retain(|_, ids| {
                ids.remove(&id);
                !ids.is_empty()
            });
            if let Some(inputs) = &plan.last_inputs {
                for (cell, _, _) in &inputs.cells {
                    self.fallback.watched.entry(*cell).or_default().insert(id);
                }
            }
            if plan != before {
                plan.revision = before.revision.saturating_add(1);
                changed.extend(
                    plan.segments
                        .iter()
                        .flat_map(|s| s.participants.iter().copied()),
                );
                self.wake_fallback_headquarters(&plan);
                self.defensive.pending.insert(plan.source);
                if plan.phase == FallbackPhase::Complete && before.phase != FallbackPhase::Complete
                {
                    for unit in plan.segments.iter().flat_map(|s| &s.participants) {
                        self.request_operational_reintegration(*unit);
                    }
                }
                // A lifecycle transition itself is a retained scheduling input.
                if plan.phase != before.phase && plan.phase != FallbackPhase::Suspended {
                    plan.last_inputs = None;
                    self.fallback.pending.insert(id);
                }
            }
            if plan.segments.iter().any(|s| s.moving.is_some())
                && plan.phase != FallbackPhase::Suspended
            {
                self.fallback.pending.insert(id);
            }
            self.dirty_command_source(plan.source);
            self.fallback.records.insert(id, plan);
        }
        changed
    }

    fn advance_fallback(&mut self, plan: &mut FallbackPlan) {
        let mut unavailable = BTreeSet::new();
        for id in plan.segments.iter().flat_map(|s| &s.participants).copied() {
            if self.defensive_manual(id) && plan.released.insert(id) {
                self.request_operational_reintegration(id);
            }
            if plan.released.contains(&id)
                || !self.unit(id).is_some_and(Unit::is_organised_combat_unit)
                || self.engagement_for_unit(id).is_some()
                || self.offensive.controllers.contains_key(&id)
            {
                unavailable.insert(id);
            }
        }
        for segment in &mut plan.segments {
            segment.established.retain(|id| {
                !unavailable.contains(id)
                    && self
                        .unit(*id)
                        .is_some_and(|u| segment.targets.get(id) == Some(&u.position()))
            });
            for (&id, &target) in &segment.targets {
                if !unavailable.contains(&id)
                    && self.unit(id).is_some_and(|u| u.position() == target)
                {
                    segment.established.insert(id);
                }
            }
            if segment
                .moving
                .is_some_and(|id| segment.established.contains(&id) || unavailable.contains(&id))
            {
                segment.moving = None;
            }
            if plan.phase != FallbackPhase::Complete {
                // A manual override releases its participant. Refill missing target
                // slots using surplus inside this same segment, without touching queues.
                for target in segment.cells.clone() {
                    if segment
                        .targets
                        .iter()
                        .any(|(id, c)| !unavailable.contains(id) && *c == target)
                    {
                        continue;
                    }
                    let donor = segment
                        .participants
                        .iter()
                        .copied()
                        .filter(|id| !unavailable.contains(id) && segment.moving != Some(*id))
                        .filter(|id| {
                            segment.targets.get(id).is_some_and(|old| {
                                segment
                                    .targets
                                    .iter()
                                    .filter(|(other, c)| !unavailable.contains(other) && *c == old)
                                    .count()
                                    > 1
                            })
                        })
                        .min_by_key(|id| (segment.established.contains(id), *id));
                    if let Some(id) = donor {
                        segment.targets.insert(id, target);
                        segment.established.remove(&id);
                    }
                }
            }
            let available = segment
                .participants
                .iter()
                .filter(|id| !unavailable.contains(id))
                .count();
            if plan.phase != FallbackPhase::Complete
                && (available < segment.cells.len()
                    || (segment.established.is_empty() && available < 2))
            {
                plan.phase = FallbackPhase::Suspended;
                plan.reason = Some(if !plan.released.is_empty() {
                    FallbackReason::ManualOrders
                } else {
                    FallbackReason::EngagedCover
                });
                self.clear_fallback_movements(plan);
                return;
            }
        }
        if plan.phase == FallbackPhase::Complete {
            return;
        }
        let prepared = plan.segments.iter().all(|s| !s.established.is_empty());
        if prepared && plan.phase == FallbackPhase::Preparing {
            plan.phase = FallbackPhase::Executing;
        }
        let neighbour_anchors = plan
            .segments
            .iter()
            .map(|s| !s.established.is_empty())
            .collect::<Vec<_>>();
        if plan.reason == Some(FallbackReason::WaitingForCapacity) {
            plan.reason = None;
        }
        for index in 0..plan.segments.len() {
            let segment = &plan.segments[index];
            if let Some(id) = segment.moving {
                if self.orders.get(&id).is_some_and(|o| o.status().is_active()) {
                    let route_safe = self.orders.get(&id).is_some_and(|order| {
                        order.remaining_path().iter().all(|cell| {
                            self.control_at(*cell)
                                == Some(TerritorialControl::Controlled(plan.faction))
                                && !self.fallback_hostile_occupant(plan.faction, *cell)
                        })
                    });
                    if route_safe {
                        continue;
                    }
                    let target = segment.targets[&id];
                    // Recheck a bounded friendly alternative before declaring the route lost.
                    if self.issue_fallback_movement(plan, id, target) {
                        continue;
                    }
                    plan.segments[index].compromised = Some(FallbackReason::RouteLost);
                    plan.phase = FallbackPhase::Suspended;
                    plan.reason = Some(FallbackReason::RouteLost);
                    self.clear_fallback_movements(plan);
                    return;
                }
                // Failed physical routes are latched until explicit Resume.
                plan.phase = FallbackPhase::Suspended;
                plan.reason = Some(FallbackReason::RouteLost);
                plan.segments[index].compromised = Some(FallbackReason::RouteLost);
                self.clear_fallback_movements(plan);
                return;
            }
            let anchors_ready = (index == 0 || neighbour_anchors[index - 1])
                && (index + 1 == neighbour_anchors.len() || neighbour_anchors[index + 1]);
            if !segment.established.is_empty() && !anchors_ready {
                continue;
            }
            let mut waiting = segment
                .participants
                .iter()
                .copied()
                .filter(|id| !unavailable.contains(id) && !segment.established.contains(id))
                .collect::<Vec<_>>();
            waiting.sort_by_key(|id| {
                (
                    self.blocking_occupant_for(*id, segment.targets[id])
                        .is_some(),
                    self.defensive_operation(plan.source)
                        .is_none_or(|r| !r.reserves.contains_key(id)),
                    self.unit(*id)
                        .map_or(u64::MAX, |u| u.position().distance_to(segment.targets[id])),
                    *id,
                )
            });
            let Some(unit) = waiting.first().copied() else {
                continue;
            };
            let target = segment.targets[&unit];
            // Rear staging can already occupy another wave's destination.
            // Let that wave vacate before admitting this one; no route failure
            // has occurred and the existing target watches supply the retry.
            if self.blocking_occupant_for(unit, target).is_some()
                && self.occupants_at(target).iter().any(|other| {
                    !unavailable.contains(other)
                        && plan.segments.iter().any(|s| {
                            s.targets
                                .get(other)
                                .is_some_and(|destination| *destination != target)
                        })
                })
            {
                plan.reason = Some(FallbackReason::WaitingForCapacity);
                continue;
            }
            if !self.issue_fallback_movement(plan, unit, target) {
                plan.phase = FallbackPhase::Suspended;
                plan.reason = Some(FallbackReason::RouteLost);
                plan.segments[index].compromised = Some(FallbackReason::RouteLost);
                self.clear_fallback_movements(plan);
                return;
            }
            plan.segments[index].moving = Some(unit);
        }
        let covered = plan.segments.iter().all(|s| {
            s.cells
                .iter()
                .all(|c| s.established.iter().any(|id| s.targets.get(id) == Some(c)))
        });
        let all_arrived = plan.segments.iter().all(|s| {
            s.participants
                .iter()
                .all(|id| unavailable.contains(id) || s.established.contains(id))
        });
        if covered && all_arrived {
            plan.phase = if plan.phase == FallbackPhase::Establishing {
                FallbackPhase::Complete
            } else {
                FallbackPhase::Establishing
            };
        }
    }

    fn issue_fallback_movement(
        &mut self,
        plan: &FallbackPlan,
        unit: UnitId,
        target: MicroHexCoord,
    ) -> bool {
        if self.defensive_manual(unit)
            || self.offensive.controllers.contains_key(&unit)
            || self.fallback_destination_reason(plan, target).is_some()
        {
            return false;
        }
        let Some(position) = self.unit(unit).map(Unit::position) else {
            return false;
        };
        self.record_work(crate::WorkMetric::FallbackRoutes, 1);
        let Ok(RoutePlan::Found(route)) = crate::movement::plan_friendly_route_from(
            self,
            unit,
            position,
            target,
            TravelTicks::new(
                crate::DefensivePosture::Balanced
                    .rules()
                    .fallback_route_ticks,
            ),
        ) else {
            return false;
        };
        let revision = self
            .orders
            .get(&unit)
            .map_or(1, |o| o.revision().saturating_add(1));
        self.orders.insert(
            unit,
            MovementOrder::new(
                unit,
                target,
                route,
                self.clock.elapsed(),
                revision,
                UnitEntryCause::FrontlineDeployment,
                MovementPlanSource::Fallback { plan_id: plan.id },
            ),
        );
        self.synchronize_movement_order_index(unit);
        self.recovery_candidates.remove(&unit);
        true
    }
}
