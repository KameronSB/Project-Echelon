//! Complete-plan deployment using the existing movement, occupancy and effective OOB rules.
use super::*;
use crate::relocation::*;

mod batch;
mod deployment;
mod march;
mod player_march;
pub use batch::PlayerMarchBatch;

// Older command shapes retain the exact V1/V1.1 admission bounds.
const LEGACY_PARTICIPANTS: usize = 64;
const LEGACY_GROUPS: usize = 16;

struct MarchDeployment {
    participants: Vec<RelocationAssignment>,
    areas: Vec<RelocationArea>,
    excluded: Vec<RelocationExclusion>,
    work: RelocationPlanningWork,
    routing_work: FormationMarchRoutingWork,
}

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

    /// Count the currently authorised hold and travel leases that an explicit
    /// frontage assignment would supersede. No route or geometry work is run.
    pub fn frontline_march_release(&self, owner: FormationId) -> (usize, usize) {
        self.review_frontline_marches(owner)
            .map_or((0, 0), |units| {
                units.into_iter().fold((0, 0), |(holding, active), unit| {
                    let arrived = self
                        .relocation_owner(unit)
                        .and_then(|id| self.relocation_plan(id))
                        .and_then(|p| {
                            p.participants
                                .binary_search_by_key(&unit, |m| m.unit_id)
                                .ok()
                                .and_then(|index| p.participants.get(index))
                        })
                        .is_some_and(|p| p.status == RelocationParticipantStatus::Arrived);
                    (
                        holding + usize::from(arrived),
                        active + usize::from(!arrived),
                    )
                })
            })
    }

    /// Walk only this effective command tree. Corps lines allocate their actual
    /// eligible subordinate branches, rather than inheriting direct loose units.
    fn relocation_leases_below(&self, owner: FormationId, frontage: bool) -> BTreeSet<UnitId> {
        if self.relocations.owners.is_empty() {
            return BTreeSet::new();
        }
        let mut units = BTreeSet::new();
        let mut pending = vec![owner];
        while let Some(id) = pending.pop() {
            let Some(record) = self.oob.formation(id).filter(|r| r.is_active()) else {
                continue;
            };
            units.extend(
                record
                    .unit()
                    .into_iter()
                    .chain(record.hq_unit())
                    .filter(|u| self.relocation_owner(*u).is_some()),
            );
            if frontage && record.kind() == FormationKind::ArmyCorps {
                pending.extend(self.front_line_eligible_subordinates_for_formation(id));
            } else if frontage && record.kind() == FormationKind::Army {
                pending.extend(
                    self.oob
                        .effective_children(id, self.clock.elapsed())
                        .into_iter()
                        .filter(|child| {
                            child.is_active()
                                && child.kind() == FormationKind::ArmyCorps
                                && child.capabilities().is_independently_commandable()
                        })
                        .map(FormationRecord::id),
                );
            } else {
                pending.extend(
                    self.oob
                        .effective_children(id, self.clock.elapsed())
                        .into_iter()
                        .map(FormationRecord::id),
                );
            }
        }
        units
    }

    /// An explicit frontline may replace a command's own or subordinate routine
    /// march. A subordinate cannot cancel a superior's shared march. Preserve
    /// engaged units and any overlapping independent protected duty.
    pub(super) fn review_frontline_marches(
        &self,
        owner: FormationId,
    ) -> Result<BTreeSet<UnitId>, FrontLineRejection> {
        let units = self.relocation_leases_below(owner, true);
        for &unit in &units {
            let Some(plan) = self
                .relocation_owner(unit)
                .and_then(|id| self.relocation_plan(id))
            else {
                return Err(FrontLineRejection::ConflictingRelocation);
            };
            let march_owner = plan.preview.request.formation;
            if (owner != march_owner
                && !self
                    .oob
                    .is_effective_ancestor_of(owner, march_owner, self.clock.elapsed()))
                || !self.relocation_member_remains_authorised(plan, unit)
                || self.engagement_for_unit(unit).is_some()
                || self.has_active_destination_intent(unit)
                || self.offensive.controllers.contains_key(&unit)
                || self.mission_owns_unit(unit)
                || self.coherent_reserve_holds(unit)
                || self
                    .fallback_plans()
                    .any(|p| self.fallback_holds_unit(p.source, unit))
                || self.orders.get(&unit).is_some_and(|order| {
                    order.status().is_active()
                        && order.source()
                            != (MovementPlanSource::FormationRelocation { plan_id: plan.id })
                })
            {
                return Err(FrontLineRejection::ConflictingRelocation);
            }
        }
        Ok(units)
    }

    pub(super) fn release_frontline_marches(&mut self, units: BTreeSet<UnitId>) {
        let plans: BTreeSet<_> = units
            .iter()
            .filter_map(|&unit| self.relocation_owner(unit))
            .collect();
        for unit in units {
            self.release_relocation_unit(unit, RelocationReleaseReason::Superseded, true);
        }
        for plan in plans {
            let ended = self.relocation_plan(plan).is_some_and(|record| {
                record
                    .participants
                    .iter()
                    .all(|p| self.relocation_owner(p.unit_id) != Some(plan))
            });
            if ended && let Some(record) = self.relocations.records.get_mut(&plan) {
                record.status = RelocationStatus::Cancelled;
            }
        }
    }

    /// A reporting handoff can keep an internal march intact. A lease issued
    /// by a superior outside the moving branch is released only if the new
    /// reporting edge takes the branch outside that superior's authority.
    /// Include physical HQ leases and manually overridden Battalion peers.
    pub(super) fn handoff_releases_superior_march(
        &self,
        root: FormationId,
        target: Option<FormationId>,
    ) -> bool {
        let now = self.clock.elapsed();
        let below = |parent, child| {
            parent == child || self.oob.is_effective_ancestor_of(parent, child, now)
        };
        self.relocation_leases_below(root, false)
            .into_iter()
            .any(|unit| {
                self.relocation_owner(unit)
                    .and_then(|id| self.relocation_plan(id))
                    .is_some_and(|plan| {
                        let owner = plan.preview.request.formation;
                        !below(root, owner) && target.is_none_or(|dest| !below(owner, dest))
                    })
            })
    }

    /// Reporting changes preserve the same march while its original root still
    /// commands the participant. Only a branch departing that authority loses its
    /// old lease. The caller publishes this on the reviewed handoff candidate.
    pub(super) fn reconcile_handoff_relocations(&mut self, roots: &[FormationId]) {
        let units: BTreeSet<_> = roots
            .iter()
            .flat_map(|&root| self.relocation_leases_below(root, false))
            .collect();
        for unit in units {
            if self
                .relocation_owner(unit)
                .and_then(|id| self.relocation_plan(id))
                .is_some_and(|plan| !self.relocation_member_remains_authorised(plan, unit))
            {
                self.release_relocation_unit(
                    unit,
                    RelocationReleaseReason::MembershipChanged,
                    true,
                );
            }
        }
    }

    /// Current eligibility and actual physical HQ, if the command owns one.
    /// Organic Regiments may assemble by coordinate under their effective
    /// Division or Brigade. Their parent's HQ is never a participant.
    pub fn formation_march_headquarters(
        &self,
        formation: FormationId,
        faction: FactionId,
    ) -> Result<Option<UnitId>, RelocationRejection> {
        let record = self
            .oob
            .formation(formation)
            .ok_or(RelocationRejection::UnknownFormation)?;
        if record.faction() != faction {
            return Err(RelocationRejection::WrongFaction);
        }
        if !matches!(
            record.kind(),
            FormationKind::ArmyGroup
                | FormationKind::Army
                | FormationKind::ArmyCorps
                | FormationKind::Division
                | FormationKind::Brigade
                | FormationKind::Regiment
                | FormationKind::AdHocGroup
        ) {
            return Err(RelocationRejection::UnsupportedScope);
        }
        if !record.is_active() {
            return Err(RelocationRejection::NotCommandable);
        }
        if let Some(headquarters) = record.hq_unit() {
            if !record.capabilities().is_independently_commandable() {
                return Err(RelocationRejection::NotCommandable);
            }
            if !self.unit(headquarters).is_some_and(|unit| {
                unit.role() == UnitRole::Headquarters && unit.faction() == faction
            }) {
                return Err(RelocationRejection::InvalidPhysicalHeadquarters(
                    headquarters,
                ));
            }
            return Ok(Some(headquarters));
        }
        // A real command container, or an organic group under an active
        // operational command, may use a virtual assembly anchor. Never lease
        // a shared host headquarters as part of the subformation.
        if record.capabilities().is_independently_commandable()
            || self
                .oob
                .effective_parent(formation, self.clock.elapsed())
                .is_some_and(|parent| {
                    parent.is_active()
                        && parent.faction() == faction
                        && parent.capabilities().is_independently_commandable()
                })
        {
            return Ok(None);
        }
        Err(RelocationRejection::MissingPhysicalHeadquarters)
    }

    // V1 and V1.1 command replays keep their original echelon and independent
    // execution requirements. V1.2 is the distinct player entry point.
    fn check_legacy_relocation_scope(
        &self,
        request: RelocationRequest,
    ) -> Result<(), RelocationRejection> {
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
        if record.hq_unit().is_some() {
            if !record.capabilities().can_execute_operations() {
                return Err(RelocationRejection::NotCommandable);
            }
        } else if record.kind() != FormationKind::Regiment
            || self
                .oob
                .effective_parent(request.formation, self.clock.elapsed())
                .is_none_or(|parent| {
                    !parent.is_active()
                        || !matches!(
                            parent.kind(),
                            FormationKind::Division | FormationKind::Brigade
                        )
                        || !parent.capabilities().can_execute_operations()
                        || !parent
                            .hq_unit()
                            .and_then(|id| self.unit(id))
                            .is_some_and(Unit::is_on_map)
                })
        {
            return Err(RelocationRejection::MissingPhysicalHeadquarters);
        }
        Ok(())
    }

    fn relocation_membership(
        &self,
        request: RelocationRequest,
    ) -> Result<(Option<UnitId>, Vec<RelocationMember>), RelocationRejection> {
        let headquarters =
            self.formation_march_headquarters(request.formation, request.issuing_faction)?;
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
        self.check_legacy_relocation_scope(request)?;
        if self.branch_handoff_pending(request.formation) {
            return Err(RelocationRejection::WithdrawalRequired(
                "Cancel or resolve this command's pending handoff before replacing its movement."
                    .into(),
            ));
        }
        let (headquarters, membership) = self.relocation_membership(request)?;
        let headquarters = headquarters.ok_or(RelocationRejection::MissingPhysicalHeadquarters)?;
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
                if self.has_player_order(id) {
                    return Err(RelocationRejection::WithdrawalRequired(format!(
                        "Select unit {id} and choose Resume plan before relocating this formation."
                    )));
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
                units
                    .entry(id)
                    .or_insert_with(|| self.relocation_cohort(request.formation, member.formation));
            }
        }
        if units.len() > LEGACY_PARTICIPANTS {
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
        if group_ids.len() > LEGACY_GROUPS {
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
        let pace = crate::movement::mixed_pace(units.keys().filter_map(|&id| self.unit(id)));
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
                pace,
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
        let order_revisions = self.relocation_order_revisions(&participants);
        Ok(RelocationPreview {
            request,
            headquarters: Some(headquarters),
            membership,
            participants,
            areas,
            work,
            order_revisions,
        })
    }

    fn relocation_order_revisions(
        &self,
        assignments: &[RelocationAssignment],
    ) -> Vec<(UnitId, Option<u64>, Option<u64>)> {
        assignments
            .iter()
            .map(|p| {
                (
                    p.unit_id,
                    self.order(p.unit_id).map(MovementOrder::revision),
                    self.destination_intent(p.unit_id)
                        .map(DestinationIntent::revision),
                )
            })
            .collect()
    }

    /// Preserve the nearest actual Regiment, then Brigade, then the march owner.
    fn relocation_cohort(&self, owner: FormationId, member: FormationId) -> FormationId {
        let mut brigade = None;
        let mut ancestor = Some(member);
        while let Some(id) = ancestor {
            let Some(record) = self.oob.formation(id) else {
                break;
            };
            if record.kind() == FormationKind::Regiment {
                return id;
            }
            if record.kind() == FormationKind::Brigade && brigade.is_none() {
                brigade = Some(id);
            }
            if id == owner {
                return brigade.unwrap_or(owner);
            }
            ancestor = self
                .oob
                .effective_parent(id, self.clock.elapsed())
                .map(FormationRecord::id);
        }
        owner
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
        self.install_formation_relocation(fresh, &[], false)
    }

    fn install_formation_relocation(
        &mut self,
        fresh: RelocationPreview,
        excluded: &[RelocationExclusion],
        append: bool,
    ) -> RelocationCommandResult {
        let Some(next_id) = self.relocations.next_id.checked_add(1) else {
            return RelocationCommandResult::Rejected(RelocationRejection::IdentityExhausted);
        };
        let id = RelocationPlanId(next_id);
        // All fallible work ends above. Install already validated ordinary routes as one command.
        let cause = crate::movement::mixed_pace(
            fresh
                .participants
                .iter()
                .filter_map(|p| self.unit(p.unit_id)),
        )
        .map_or(
            UnitEntryCause::FrontlineDeployment,
            UnitEntryCause::PacedDeployment,
        );
        let mut participants = Vec::new();
        for assignment in &fresh.participants {
            let unit_id = assignment.unit_id;
            // Preserve the in-progress edge and every existing waypoint for
            // a validated append. Transfer ownership only after full admission.
            let retained = if append {
                self.relocation_owner(unit_id).and_then(|prior| {
                    self.order(unit_id)
                        .filter(|order| {
                            order.status().is_active()
                                && order.source()
                                    == MovementPlanSource::FormationRelocation { plan_id: prior }
                        })
                        .cloned()
                })
            } else {
                None
            };
            self.release_relocation_unit(unit_id, RelocationReleaseReason::Superseded, false);
            if let Some(owner) = self.offensive.controllers.get(&unit_id).copied() {
                self.release_offensive_participant(owner, unit_id);
            }
            self.cancel_destination_intent_only(
                unit_id,
                DestinationIntentCancellationReason::ReplacedByMovement,
            );
            let source = MovementPlanSource::FormationRelocation { plan_id: id };
            let revision = self
                .order(unit_id)
                .map_or(1, |order| order.revision().saturating_add(1));
            let arrived = retained.is_none() && assignment.origin == assignment.destination;
            let mut order = if let Some(mut prior) = retained {
                if prior.destination() == Some(assignment.destination) {
                    prior.set_source(source);
                } else {
                    prior.append(assignment.destination, cause, source);
                }
                prior
            } else {
                MovementOrder::new(
                    unit_id,
                    assignment.destination,
                    assignment.route.clone(),
                    self.clock.elapsed(),
                    revision,
                    cause,
                    source,
                )
            };
            if arrived {
                order.pop_front_waypoint();
                order.set_active_route(None);
                order.set_status(OrderStatus::Completed);
            } else {
                self.recovery_candidates.remove(&unit_id);
            }
            self.orders.insert(unit_id, order);
            self.synchronize_movement_order_index(unit_id);
            self.relocations.owners.insert(unit_id, id);
            *self.relocation_active_ids = None;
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
        participants.extend(excluded.iter().map(|p| RelocationParticipant {
            unit_id: p.unit_id,
            // This coordinate is historical context only for nonparticipants.
            destination: p.origin.unwrap_or(fresh.request.hq_destination),
            status: RelocationParticipantStatus::Excluded(p.reason),
        }));
        participants.sort_by_key(|participant| participant.unit_id);
        let status = Self::relocation_status(&participants);
        self.relocations.next_id = next_id;
        self.invalidate_command_destinations();
        self.relocations.records.insert(
            id,
            RelocationPlan {
                id,
                preview: fresh,
                participants,
                status,
                issued_at: self.clock.elapsed(),
            },
        );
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
        *self.relocation_active_ids = None;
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
            GameCommand::RepositionFormation { .. }
                | GameCommand::MarchFormation { .. }
                | GameCommand::AppendFormationMarch { .. }
                | GameCommand::PlayerFormationMarch { .. }
                | GameCommand::CancelFormationRelocation { .. }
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

    /// Check held snapshots after structural and effective assignment boundaries.
    pub(super) fn reconcile_relocation_membership(&mut self) -> Vec<UnitId> {
        let revision = (
            self.oob_structure_revision,
            self.operational_membership_revision,
        );
        if *self.relocation_checked_membership == Some(revision) {
            return Vec::new();
        }
        *self.relocation_checked_membership = Some(revision);
        let mut changed = Vec::new();
        for id in self.active_relocation_ids() {
            let Some(plan) = self.relocations.records.get(&id) else {
                continue;
            };
            // Walk only admitted physical units. A new attachment cannot enlarge
            // work for an old plan or revoke its unrelated retained members.
            let participant_ids = plan
                .participants
                .iter()
                .filter(|p| {
                    self.relocation_owner(p.unit_id) == Some(id)
                        && !self.relocation_member_remains_authorised(plan, p.unit_id)
                })
                .map(|p| p.unit_id)
                .collect::<Vec<_>>();
            for unit_id in participant_ids {
                if self.relocation_owner(unit_id) == Some(id) {
                    self.release_relocation_unit(
                        unit_id,
                        RelocationReleaseReason::MembershipChanged,
                        true,
                    );
                    changed.push(unit_id);
                }
            }
        }
        changed
    }

    fn relocation_member_remains_authorised(&self, plan: &RelocationPlan, unit: UnitId) -> bool {
        let request = plan.preview.request;
        if self.countries.explicit
            && self
                .command_formation_country(request.formation)
                .is_none_or(|country| self.unit_country(unit) != Some(country))
        {
            return false;
        }
        let Some(mut record) = self
            .oob
            .battalion_formation_for_unit(unit)
            .or_else(|| self.oob.hq_formation_for_unit(unit))
        else {
            return false;
        };
        if record.hq_unit() == Some(unit)
            && !plan
                .preview
                .membership
                .iter()
                .any(|member| member.formation == record.id() && member.headquarters == Some(unit))
        {
            return false;
        }
        for _ in 0..self.oob.formations().len() {
            if !record.is_active() || record.faction() != request.issuing_faction {
                return false;
            }
            if record.id() == request.formation {
                return true;
            }
            let Some(parent) = self.oob.effective_parent(record.id(), self.clock.elapsed()) else {
                return false;
            };
            record = parent;
        }
        false
    }

    fn active_relocation_ids(&self) -> BTreeSet<RelocationPlanId> {
        self.relocations.owners.values().copied().collect()
    }

    /// Passive progress evaluation: no routing, target replacement, repair or synthetic arrival.
    pub(super) fn refresh_formation_relocations(&mut self) -> Vec<UnitId> {
        let mut changed = Vec::new();
        // Leases survive completion and are still assessed for new obstacles.
        // Only ownership mutations invalidate the derived stable ID sequence.
        let ids = self
            .relocation_active_ids
            .take()
            .unwrap_or_else(|| self.active_relocation_ids());
        for &id in &ids {
            let Some(plan) = self.relocations.records.get_mut(&id) else {
                continue;
            };
            let faction = plan.preview.request.issuing_faction;
            // Progress evaluation only reads live unit, engagement, control and
            // order state. Reuse the admitted participant allocation.
            let mut participants = std::mem::take(&mut plan.participants);
            for participant in &mut participants {
                if self.relocation_owner(participant.unit_id) != Some(id) {
                    continue;
                }
                let status = self.relocation_progress(id, faction, participant);
                if status != participant.status {
                    participant.status = status;
                    changed.push(participant.unit_id);
                }
            }
            let status = Self::relocation_status(&participants);
            if let Some(plan) = self.relocations.records.get_mut(&id) {
                plan.participants = participants;
                plan.status = status;
            }
        }
        *self.relocation_active_ids = Some(ids);
        changed
    }

    fn relocation_status(participants: &[RelocationParticipant]) -> RelocationStatus {
        use RelocationParticipantStatus as Status;
        if participants
            .iter()
            .any(|p| matches!(p.status, Status::Stalled(_) | Status::Released(_)))
        {
            RelocationStatus::Stalled
        } else if participants.iter().any(|p| p.status == Status::Moving) {
            RelocationStatus::Moving
        } else if participants
            .iter()
            .any(|p| matches!(p.status, Status::Excluded(_)))
        {
            RelocationStatus::PartialCompletion
        } else {
            RelocationStatus::Completed
        }
    }

    fn relocation_progress(
        &self,
        id: RelocationPlanId,
        faction: FactionId,
        participant: &RelocationParticipant,
    ) -> RelocationParticipantStatus {
        use RelocationBlockReason as Reason;
        use RelocationParticipantStatus as Status;
        let unit_id = participant.unit_id;
        let Some(unit) = self.unit(unit_id).filter(|unit| {
            unit.disposition() == UnitDisposition::Active
                && (unit.role() == UnitRole::Headquarters || unit.strength().value() != 0)
        }) else {
            return Status::Stalled(Reason::Ineligible);
        };
        if self.engagement_for_unit(unit_id).is_some() {
            return Status::Stalled(Reason::Engaged);
        }
        if self.control_at(participant.destination) != Some(TerritorialControl::Controlled(faction))
        {
            return Status::Stalled(Reason::DestinationNoLongerFriendly);
        }
        if unit.position() == participant.destination
            && self
                .order(unit_id)
                .is_none_or(|order| !order.status().is_active())
        {
            return Status::Arrived;
        }
        let Some(order) = self.order(unit_id).filter(|order| {
            order.source() == (MovementPlanSource::FormationRelocation { plan_id: id })
        }) else {
            return Status::Stalled(Reason::Interrupted);
        };
        match order.status() {
            OrderStatus::Moving | OrderStatus::Waiting => Status::Moving,
            OrderStatus::Blocked => Status::Stalled(Reason::MovementBlocked(order.block_reason())),
            OrderStatus::Completed | OrderStatus::Cancelled => Status::Stalled(Reason::Interrupted),
        }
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
