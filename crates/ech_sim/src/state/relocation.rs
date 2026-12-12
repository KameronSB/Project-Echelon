//! Complete-plan deployment using the existing movement, occupancy and effective OOB rules.
use super::*;
use crate::relocation::*;

impl GameState {
    pub fn relocation_plans(&self) -> impl Iterator<Item = &RelocationPlan> {
        self.relocations.records.values()
    }

    pub fn relocation_plan(&self, id: RelocationPlanId) -> Option<&RelocationPlan> {
        self.relocations.records.get(&id)
    }

    pub fn formation_relocation(&self, formation: FormationId) -> Option<&RelocationPlan> {
        self.relocations
            .records
            .values()
            .rev()
            .find(|plan| plan.preview.request.formation == formation)
    }

    pub fn relocation_owner(&self, unit: UnitId) -> Option<RelocationPlanId> {
        self.relocations.owners.get(&unit).copied()
    }

    fn relocation_membership(
        &self,
        request: RelocationRequest,
    ) -> Result<(UnitId, Vec<RelocationMember>), RelocationRejection> {
        let record = self
            .oob
            .formation(request.formation)
            .ok_or(RelocationRejection::UnknownFormation)?;
        if record.faction() != request.issuing_faction {
            return Err(RelocationRejection::WrongFaction);
        }
        if !matches!(
            record.kind(),
            FormationKind::Division | FormationKind::Brigade | FormationKind::Regiment
        ) {
            return Err(RelocationRejection::UnsupportedScope);
        }
        if !record.is_active() || !record.capabilities().can_execute_operations() {
            return Err(RelocationRejection::NotCommandable);
        }
        let headquarters = record
            .hq_unit()
            .ok_or(RelocationRejection::MissingPhysicalHeadquarters)?;
        if !self.unit(headquarters).is_some_and(|unit| {
            unit.role() == UnitRole::Headquarters && unit.faction() == request.issuing_faction
        }) {
            return Err(RelocationRejection::InvalidPhysicalHeadquarters(
                headquarters,
            ));
        }
        let mut members = Vec::new();
        let mut pending = vec![request.formation];
        while let Some(id) = pending.pop() {
            let Some(record) = self.oob.formation(id).filter(|record| record.is_active()) else {
                continue;
            };
            if record.faction() != request.issuing_faction {
                return Err(RelocationRejection::WrongFaction);
            }
            members.push(RelocationMember {
                formation: id,
                effective_parent: self
                    .oob
                    .effective_parent(id, self.clock.elapsed())
                    .map(FormationRecord::id),
                unit: record.unit(),
                headquarters: record.hq_unit(),
            });
            // Every visited record consumes the same finite structural budget.
            if members.len() > RELOCATION_MAX_PARTICIPANTS * 3 {
                return Err(RelocationRejection::ParticipantLimit);
            }
            pending.extend(
                self.oob
                    .effective_children(id, self.clock.elapsed())
                    .into_iter()
                    .map(FormationRecord::id),
            );
        }
        members.sort_by_key(|member| member.formation);
        Ok((headquarters, members))
    }

    /// Read-only complete proposal. Candidate allocation is greedy, bounded and deterministic.
    /// The same derivation is used at admission; no unit, order or owner changes here.
    pub fn preview_formation_relocation(
        &self,
        request: RelocationRequest,
    ) -> Result<RelocationPreview, RelocationRejection> {
        let (headquarters, membership) = self.relocation_membership(request)?;
        let mut units = BTreeMap::new();
        for member in &membership {
            for (id, physical_hq) in member
                .unit
                .into_iter()
                .map(|id| (id, false))
                .chain(member.headquarters.into_iter().map(|id| (id, true)))
            {
                let unit = self
                    .unit(id)
                    .ok_or(RelocationRejection::IneligibleParticipant(id))?;
                if unit.faction() != request.issuing_faction {
                    return Err(RelocationRejection::WrongFaction);
                }
                if physical_hq && unit.role() != UnitRole::Headquarters {
                    return Err(RelocationRejection::InvalidPhysicalHeadquarters(id));
                }
                if self.engagement_for_unit(id).is_some() {
                    return Err(RelocationRejection::EngagedParticipant(id));
                }
                if !unit.may_manoeuvre()
                    || unit.disposition() != UnitDisposition::Active
                    || unit.strength().value() == 0
                    || self
                        .order(id)
                        .is_some_and(|order| order.status() == OrderStatus::Blocked)
                {
                    return Err(RelocationRejection::IneligibleParticipant(id));
                }
                let mut cohort = request.formation;
                let mut brigade = None;
                // Preserve the nearest real Regiment, otherwise the nearest actual
                // Brigade/owner. Borrowed command-host HQs are never participants.
                let mut ancestor = Some(member.formation);
                while let Some(id) = ancestor {
                    let Some(record) = self.oob.formation(id) else {
                        break;
                    };
                    if record.kind() == FormationKind::Regiment {
                        cohort = id;
                        break;
                    }
                    if record.kind() == FormationKind::Brigade && brigade.is_none() {
                        brigade = Some(id);
                    }
                    if id == request.formation {
                        cohort = brigade.unwrap_or(request.formation);
                        break;
                    }
                    ancestor = self
                        .oob
                        .effective_parent(id, self.clock.elapsed())
                        .map(FormationRecord::id);
                }
                // A direct leaf or ad hoc attachment has the real commanding owner as fallback.
                units.entry(id).or_insert(cohort);
            }
        }
        if units.len() > RELOCATION_MAX_PARTICIPANTS {
            return Err(RelocationRejection::ParticipantLimit);
        }
        if units.len() < 2 {
            return Err(RelocationRejection::NoParticipants);
        }
        let group_ids = units
            .iter()
            .filter(|(id, _)| **id != headquarters)
            .map(|(_, cohort)| *cohort)
            .collect::<BTreeSet<_>>();
        if group_ids.len() > RELOCATION_MAX_GROUPS {
            return Err(RelocationRejection::GroupLimit);
        }
        let groups = group_ids.into_iter().collect::<Vec<_>>();
        let mut centres = BTreeMap::new();
        for (index, group) in groups.iter().copied().enumerate() {
            let count_in_row = (groups.len() - index / 3 * 3).min(3);
            let lateral = match count_in_row {
                1 => 0,
                2 => {
                    if index % 3 == 0 {
                        1
                    } else {
                        -1
                    }
                }
                _ => 1 - index as i32 % 3,
            };
            let forward = 3 + i32::try_from(index / 3).unwrap_or(0) * 3;
            centres.insert(
                group,
                relocation_offset(request.hq_destination, request.facing, forward, lateral)?,
            );
        }
        let mut work = RelocationPlanningWork::default();
        let mut reservations = BTreeMap::<MicroHexCoord, u16>::new();
        for order in self
            .active_movement_order_ids
            .iter()
            .filter_map(|id| self.orders.get(id))
        {
            if units.contains_key(&order.unit_id()) {
                continue;
            }
            if let (Some(destination), Some(unit)) =
                (order.destination(), self.unit(order.unit_id()))
                && destination != unit.position()
            {
                let reserved = reservations.entry(destination).or_default();
                *reserved = reserved.saturating_add(unit.stack_cost().value());
            }
        }
        let mut used = BTreeSet::new();
        let mut participants = Vec::new();
        // The physical root HQ is fixed at the chosen command destination.
        let ordered = std::iter::once((headquarters, request.formation)).chain(
            units
                .iter()
                .filter(|(id, _)| **id != headquarters)
                .map(|(id, group)| (*id, *group)),
        );
        for (id, group) in ordered {
            let unit = self
                .unit(id)
                .ok_or(RelocationRejection::IneligibleParticipant(id))?;
            let centre = if id == headquarters {
                request.hq_destination
            } else {
                *centres.get(&group).ok_or(RelocationRejection::GroupLimit)?
            };
            let mut candidates = if id == headquarters {
                vec![centre]
            } else {
                centre
                    .checked_within_radius(RELOCATION_CANDIDATE_RADIUS)
                    .ok_or(RelocationRejection::CoordinateOverflow)?
                    .collect::<Vec<_>>()
            };
            work.candidates += candidates.len();
            candidates.retain(|cell| {
                !used.contains(cell)
                    && self
                        .map
                        .get(*cell)
                        .is_some_and(|tile| tile.is_traversable())
                    && self.control_at(*cell)
                        == Some(TerritorialControl::Controlled(request.issuing_faction))
                    && self.blocking_occupant_for(id, *cell).is_none()
                    && self
                        .stack_load(*cell)
                        .value()
                        .saturating_sub(if *cell == unit.position() {
                            unit.stack_cost().value()
                        } else {
                            0
                        })
                        .saturating_add(unit.stack_cost().value())
                        .saturating_add(reservations.get(cell).copied().unwrap_or(0))
                        <= self.stack_capacity(*cell).value()
                    && (id == headquarters
                        || centres.iter().all(|(other, other_centre)| {
                            *other == group
                                || (cell.distance_to(centre), group)
                                    <= (cell.distance_to(*other_centre), *other)
                        }))
            });
            if candidates.is_empty() && id == headquarters {
                return Err(RelocationRejection::InvalidHeadquartersDestination);
            }
            let preferred = if id != headquarters && unit.role() == UnitRole::Headquarters {
                relocation_offset(centre, request.facing, -1, 0)?
            } else {
                centre
            };
            candidates
                .sort_by_key(|cell| (cell.distance_to(preferred), cell.distance_to(centre), *cell));
            let remaining = RELOCATION_MAX_ROUTE_NODES.saturating_sub(work.route_nodes);
            work.route_searches += 1;
            let (routes, nodes, exhausted) = crate::movement::plan_deployment_routes_with_budget(
                self,
                id,
                &candidates,
                Some(remaining.min(RELOCATION_MAX_ROUTE_NODES_PER_UNIT)),
            )
            .map_err(|_| RelocationRejection::IneligibleParticipant(id))?;
            work.route_nodes += nodes;
            if exhausted {
                return Err(RelocationRejection::SearchBudgetExhausted { unit_id: id, work });
            }
            let (destination, route) = candidates
                .into_iter()
                .find_map(|cell| routes.routes.get(&cell).cloned().map(|route| (cell, route)))
                .ok_or(RelocationRejection::NoLocalDeployment { unit_id: id, work })?;
            used.insert(destination);
            participants.push(RelocationAssignment {
                unit_id: id,
                formation: group,
                role: unit.role(),
                origin: unit.position(),
                destination,
                route,
            });
        }
        participants.sort_by_key(|participant| participant.unit_id);
        let areas = centres
            .into_iter()
            .map(|(formation, centre)| RelocationArea {
                formation,
                centre,
                destinations: participants
                    .iter()
                    .filter(|p| p.formation == formation && p.unit_id != headquarters)
                    .map(|p| p.destination)
                    .collect(),
            })
            .collect();
        let order_revisions = participants
            .iter()
            .map(|p| {
                (
                    p.unit_id,
                    self.order(p.unit_id).map(MovementOrder::revision),
                    self.destination_intents
                        .get(&p.unit_id)
                        .map(DestinationIntent::revision),
                )
            })
            .collect();
        Ok(RelocationPreview {
            request,
            headquarters,
            membership,
            participants,
            areas,
            work,
            order_revisions,
        })
    }

    pub(super) fn admit_formation_relocation(
        &mut self,
        preview: &RelocationPreview,
    ) -> RelocationCommandResult {
        let (headquarters, membership) = match self.relocation_membership(preview.request) {
            Ok(value) => value,
            Err(reason) => return RelocationCommandResult::Rejected(reason),
        };
        if headquarters != preview.headquarters || membership != preview.membership {
            return RelocationCommandResult::Rejected(RelocationRejection::MembershipChanged);
        }
        let fresh = match self.preview_formation_relocation(preview.request) {
            Ok(value) => value,
            Err(reason) => return RelocationCommandResult::Rejected(reason),
        };
        // Work observations are diagnostic and never participate in admission.
        if fresh.request != preview.request
            || fresh.headquarters != preview.headquarters
            || fresh.membership != preview.membership
            || fresh.participants != preview.participants
            || fresh.areas != preview.areas
            || fresh.order_revisions != preview.order_revisions
        {
            return RelocationCommandResult::Rejected(RelocationRejection::PreviewChanged);
        }
        let Some(next_id) = self.relocations.next_id.checked_add(1) else {
            return RelocationCommandResult::Rejected(RelocationRejection::IdentityExhausted);
        };
        let id = RelocationPlanId(next_id);
        // All fallible work ends above. Install already validated ordinary routes as one command.
        let mut participants = Vec::new();
        for assignment in &fresh.participants {
            let unit_id = assignment.unit_id;
            self.release_relocation_unit(unit_id, RelocationReleaseReason::Superseded, false);
            if let Some(owner) = self.offensive.controllers.get(&unit_id).copied() {
                self.release_offensive_participant(owner, unit_id);
            }
            self.cancel_destination_intent_only(
                unit_id,
                DestinationIntentCancellationReason::ReplacedByMovement,
            );
            let revision = self
                .order(unit_id)
                .map_or(1, |order| order.revision().saturating_add(1));
            let mut order = MovementOrder::new(
                unit_id,
                assignment.destination,
                assignment.route.clone(),
                self.clock.elapsed(),
                revision,
                UnitEntryCause::FrontlineDeployment,
                MovementPlanSource::FormationRelocation { plan_id: id },
            );
            let arrived = assignment.origin == assignment.destination;
            if arrived {
                order.pop_front_waypoint();
                order.set_active_route(None);
                order.set_status(OrderStatus::Completed);
                self.active_movement_order_ids.remove(&unit_id);
            } else {
                self.active_movement_order_ids.insert(unit_id);
                self.recovery_candidates.remove(&unit_id);
            }
            self.orders.insert(unit_id, order);
            self.relocations.owners.insert(unit_id, id);
            self.mark_assigned_front_line_pending(unit_id);
            participants.push(RelocationParticipant {
                unit_id,
                destination: assignment.destination,
                status: if arrived {
                    RelocationParticipantStatus::Arrived
                } else {
                    RelocationParticipantStatus::Moving
                },
            });
        }
        self.relocations.next_id = next_id;
        self.invalidate_command_destinations();
        self.relocations.records.insert(
            id,
            RelocationPlan {
                id,
                preview: fresh,
                participants,
                status: RelocationStatus::Moving,
                issued_at: self.clock.elapsed(),
            },
        );
        self.refresh_formation_relocations();
        RelocationCommandResult::Accepted { plan_id: id }
    }

    pub(super) fn cancel_formation_relocation(
        &mut self,
        faction: FactionId,
        id: RelocationPlanId,
    ) -> RelocationCommandResult {
        let Some(plan) = self.relocation_plan(id) else {
            return RelocationCommandResult::Rejected(RelocationRejection::UnknownPlan);
        };
        if plan.preview.request.issuing_faction != faction {
            return RelocationCommandResult::Rejected(RelocationRejection::WrongFaction);
        }
        let units = plan
            .participants
            .iter()
            .map(|p| p.unit_id)
            .collect::<Vec<_>>();
        for unit in units {
            if self.relocation_owner(unit) == Some(id) {
                self.release_relocation_unit(unit, RelocationReleaseReason::Cancelled, true);
            }
        }
        if let Some(plan) = self.relocations.records.get_mut(&id) {
            plan.status = RelocationStatus::Cancelled;
        }
        RelocationCommandResult::Cancelled { plan_id: id }
    }

    pub(super) fn release_relocation_unit(
        &mut self,
        unit: UnitId,
        reason: RelocationReleaseReason,
        clear: bool,
    ) {
        let Some(id) = self.relocations.owners.remove(&unit) else {
            return;
        };
        self.invalidate_command_destinations();
        if clear
            && self.order(unit).is_some_and(|order| {
                order.source() == (MovementPlanSource::FormationRelocation { plan_id: id })
            })
        {
            self.clear_movement_plan(unit);
        }
        if clear
            && let Some(formation) = self
                .oob
                .hq_formation_for_unit(unit)
                .map(FormationRecord::id)
        {
            self.pending_headquarters_positioning.insert(formation);
        }
        if let Some(plan) = self.relocations.records.get_mut(&id) {
            if let Some(participant) = plan.participants.iter_mut().find(|p| p.unit_id == unit) {
                participant.status = RelocationParticipantStatus::Released(reason);
            }
            plan.status = RelocationStatus::Stalled;
        }
        self.mark_assigned_front_line_pending(unit);
    }

    /// Called only after admission. Rejected manual commands never release ownership.
    pub(super) fn relocation_manual_result(
        &mut self,
        command: &GameCommand,
        result: &CommandResult,
    ) {
        if matches!(
            command,
            GameCommand::RepositionFormation { .. } | GameCommand::CancelFormationRelocation { .. }
        ) {
            return;
        }
        match result {
            CommandResult::DestinationIntentSet { unit_id, .. }
            | CommandResult::DestinationIntentAppended { unit_id, .. }
            | CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. }
            | CommandResult::MovementPlanCleared { unit_id, .. }
            | CommandResult::NoMovementPlan(unit_id) => {
                self.release_relocation_unit(*unit_id, RelocationReleaseReason::ManualOrder, false)
            }
            CommandResult::GroupAreaMove(group) | CommandResult::GroupAreaAdvance(group) => {
                for assignment in &group.assigned {
                    self.relocation_manual_result(command, &assignment.result);
                }
            }
            CommandResult::AttackOrder(attack) => {
                for unit in attack
                    .accepted_active
                    .iter()
                    .chain(&attack.accepted_reserve)
                {
                    self.release_relocation_unit(
                        *unit,
                        RelocationReleaseReason::ManualOrder,
                        false,
                    );
                }
            }
            _ => {}
        }
    }

    /// Passive progress evaluation: no routing, target replacement, repair or synthetic arrival.
    pub(super) fn refresh_formation_relocations(&mut self) -> Vec<UnitId> {
        let ids = self
            .relocations
            .owners
            .values()
            .copied()
            .collect::<BTreeSet<_>>();
        let mut changed = Vec::new();
        for id in ids {
            let Some(plan) = self.relocations.records.get(&id) else {
                continue;
            };
            let request = plan.preview.request;
            let membership_changed =
                !self
                    .relocation_membership(request)
                    .is_ok_and(|(hq, members)| {
                        hq == plan.preview.headquarters && members == plan.preview.membership
                    });
            let previous_participants = plan.participants.clone();
            if membership_changed {
                for p in &previous_participants {
                    if self.relocation_owner(p.unit_id) == Some(id) {
                        self.release_relocation_unit(
                            p.unit_id,
                            RelocationReleaseReason::MembershipChanged,
                            true,
                        );
                        changed.push(p.unit_id);
                    }
                }
                continue;
            }
            let participants = previous_participants
                .iter()
                .map(|p| {
                    let status = if self.relocation_owner(p.unit_id) != Some(id) {
                        p.status
                    } else if let Some(unit) = self.unit(p.unit_id) {
                        if !unit.may_manoeuvre()
                            || unit.disposition() != UnitDisposition::Active
                            || unit.strength().value() == 0
                        {
                            RelocationParticipantStatus::Stalled(RelocationBlockReason::Ineligible)
                        } else if self.engagement_for_unit(p.unit_id).is_some() {
                            RelocationParticipantStatus::Stalled(RelocationBlockReason::Engaged)
                        } else if self.control_at(p.destination)
                            != Some(TerritorialControl::Controlled(request.issuing_faction))
                        {
                            RelocationParticipantStatus::Stalled(
                                RelocationBlockReason::DestinationNoLongerFriendly,
                            )
                        } else if unit.position() == p.destination {
                            RelocationParticipantStatus::Arrived
                        } else if let Some(order) = self.order(p.unit_id).filter(|order| {
                            order.source()
                                == (MovementPlanSource::FormationRelocation { plan_id: id })
                        }) {
                            match order.status() {
                                OrderStatus::Moving | OrderStatus::Waiting => {
                                    RelocationParticipantStatus::Moving
                                }
                                OrderStatus::Blocked => RelocationParticipantStatus::Stalled(
                                    RelocationBlockReason::MovementBlocked(order.block_reason()),
                                ),
                                OrderStatus::Completed | OrderStatus::Cancelled => {
                                    RelocationParticipantStatus::Stalled(
                                        RelocationBlockReason::Interrupted,
                                    )
                                }
                            }
                        } else {
                            RelocationParticipantStatus::Stalled(RelocationBlockReason::Interrupted)
                        }
                    } else {
                        RelocationParticipantStatus::Stalled(RelocationBlockReason::Ineligible)
                    };
                    RelocationParticipant {
                        status,
                        ..p.clone()
                    }
                })
                .collect::<Vec<_>>();
            let status = if participants
                .iter()
                .all(|p| p.status == RelocationParticipantStatus::Arrived)
            {
                RelocationStatus::Completed
            } else if participants.iter().any(|p| {
                matches!(
                    p.status,
                    RelocationParticipantStatus::Stalled(_)
                        | RelocationParticipantStatus::Released(_)
                )
            }) {
                RelocationStatus::Stalled
            } else {
                RelocationStatus::Moving
            };
            if let Some(plan) = self.relocations.records.get_mut(&id) {
                plan.participants = participants;
                plan.status = status;
            }
        }
        changed
    }
}

/// Rotate exact axial forward/lateral basis; camera projection never participates.
fn relocation_offset(
    origin: MicroHexCoord,
    facing: HexDirection,
    forward: i32,
    lateral: i32,
) -> Result<MicroHexCoord, RelocationRejection> {
    let (mut q, mut r) = (forward + lateral, -2 * lateral);
    for _ in 0..facing as usize {
        (q, r) = (-r, q + r);
    }
    Ok(MicroHexCoord::new(
        origin
            .q()
            .checked_add(q)
            .ok_or(RelocationRejection::CoordinateOverflow)?,
        origin
            .r()
            .checked_add(r)
            .ok_or(RelocationRejection::CoordinateOverflow)?,
    ))
}

#[cfg(test)]
mod tests;
