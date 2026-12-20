//! Reviewed march admission preserves existing duties and manual authority.
use super::*;

const MAX_MARCH_WAYPOINTS: usize = 16;

impl GameState {
    /// Prepares a bounded assembly proposal and records why other members stay.
    /// The review reserves no routes, capacity, or command authority.
    pub fn preview_formation_march(
        &self,
        request: RelocationRequest,
    ) -> Result<FormationMarchReview, RelocationRejection> {
        self.preview_march(request, false, false)
    }

    /// Review a queued march using the retained destination of each member.
    /// Existing routes may be continued only for a complete, unmodified roster.
    pub fn preview_formation_march_append(
        &self,
        request: RelocationRequest,
    ) -> Result<FormationMarchReview, RelocationRejection> {
        self.preview_march(request, true, false)
    }

    pub(super) fn preview_march(
        &self,
        request: RelocationRequest,
        append: bool,
        player: bool,
    ) -> Result<FormationMarchReview, RelocationRejection> {
        if !player {
            self.check_legacy_relocation_scope(request)?;
        }
        let (headquarters, membership) = self.relocation_membership(request)?;
        let march_country = if self.countries.explicit {
            self.command_formation_country(request.formation)
        } else {
            None
        };
        let mut roster = BTreeMap::new();
        for member in &membership {
            for id in member.unit.into_iter().chain(member.headquarters) {
                roster
                    .entry(id)
                    .or_insert_with(|| self.relocation_cohort(request.formation, member.formation));
            }
        }
        if roster.len() > RELOCATION_MAX_PARTICIPANTS
            || (!player && roster.len() > LEGACY_PARTICIPANTS)
        {
            return Err(RelocationRejection::ParticipantLimit);
        }

        let command_handoff = self.branch_handoff_pending(request.formation);
        let mut eligible = BTreeMap::new();
        let mut excluded = Vec::new();
        for (unit_id, cohort) in roster {
            let reason = if command_handoff {
                Some(RelocationExclusionReason::CommandHandoff)
            } else if self.countries.explicit
                && march_country.is_none_or(|country| self.unit_country(unit_id) != Some(country))
            {
                Some(RelocationExclusionReason::DifferentCountry)
            } else if player {
                self.player_march_exclusion(unit_id, request)
            } else {
                self.march_exclusion(unit_id, request.issuing_faction, request.formation)
            };
            if let Some(reason) = reason {
                if Some(unit_id) == headquarters {
                    return Err(RelocationRejection::ProtectedHeadquarters { unit_id, reason });
                }
                excluded.push(RelocationExclusion {
                    unit_id,
                    origin: self
                        .unit(unit_id)
                        .filter(|u| u.is_on_map())
                        .map(Unit::position),
                    reason,
                });
            } else {
                eligible.insert(unit_id, cohort);
            }
        }
        if !eligible.keys().any(|id| {
            self.unit(*id)
                .is_some_and(|unit| unit.role() == UnitRole::Battalion)
        }) {
            return Err(RelocationRejection::NoMarchParticipants { excluded });
        }

        let projected = if append {
            if !excluded.is_empty() {
                return Err(RelocationRejection::UnsafeAppend);
            }
            self.march_append_origins(request, &membership, &eligible)?
        } else {
            BTreeMap::new()
        };
        let deployment = if player {
            self.plan_player_march_deployment(request, headquarters, &eligible, &projected)?
        } else {
            self.plan_formation_march_deployment(request, headquarters, &eligible, &projected)?
        };
        if append && !deployment.excluded.is_empty() {
            return Err(RelocationRejection::UnsafeAppend);
        }
        excluded.extend(deployment.excluded);
        excluded.sort_by_key(|p| p.unit_id);
        if !deployment
            .participants
            .iter()
            .any(|p| p.role == UnitRole::Battalion)
        {
            return Err(RelocationRejection::NoMarchParticipants { excluded });
        }
        let order_revisions = self.relocation_order_revisions(&deployment.participants);
        Ok(FormationMarchReview {
            preview: RelocationPreview {
                request,
                headquarters,
                membership,
                participants: deployment.participants,
                areas: deployment.areas,
                work: deployment.work,
                order_revisions,
            },
            excluded,
            routing_work: deployment.routing_work,
        })
    }

    fn march_append_origins(
        &self,
        request: RelocationRequest,
        membership: &[RelocationMember],
        eligible: &BTreeMap<UnitId, FormationId>,
    ) -> Result<BTreeMap<UnitId, MicroHexCoord>, RelocationRejection> {
        let leased = eligible
            .keys()
            .filter(|&&id| self.relocation_owner(id).is_some())
            .count();
        if leased == 0 {
            return Ok(BTreeMap::new());
        }
        let plan = self
            .formation_relocation(request.formation)
            .filter(|plan| {
                plan.preview.membership == membership
                    && matches!(
                        plan.status,
                        RelocationStatus::Moving | RelocationStatus::Completed
                    )
                    && plan.participants.len() == eligible.len()
            })
            .ok_or(RelocationRejection::UnsafeAppend)?;
        if leased != eligible.len() {
            return Err(RelocationRejection::UnsafeAppend);
        }
        let mut origins = BTreeMap::new();
        for participant in &plan.participants {
            let id = participant.unit_id;
            let order = self
                .order(id)
                .filter(|order| {
                    order.source() == MovementPlanSource::FormationRelocation { plan_id: plan.id }
                })
                .ok_or(RelocationRejection::UnsafeAppend)?;
            if self.relocation_owner(id) != Some(plan.id)
                || !eligible.contains_key(&id)
                || !matches!(
                    participant.status,
                    RelocationParticipantStatus::Arrived | RelocationParticipantStatus::Moving
                )
                || order.waypoint_count() >= MAX_MARCH_WAYPOINTS
                || self.control_at(participant.destination)
                    != Some(TerritorialControl::Controlled(request.issuing_faction))
            {
                return Err(RelocationRejection::UnsafeAppend);
            }
            let valid_order = if participant.status == RelocationParticipantStatus::Arrived {
                order.status() == OrderStatus::Completed
                    && self
                        .unit(id)
                        .is_some_and(|unit| unit.position() == participant.destination)
            } else {
                matches!(order.status(), OrderStatus::Moving | OrderStatus::Waiting)
                    && order.destination() == Some(participant.destination)
                    && order.active_route().is_some_and(|leg| {
                        leg.remaining_path().iter().all(|&cell| {
                            self.control_at(cell)
                                == Some(TerritorialControl::Controlled(request.issuing_faction))
                        })
                    })
                    && order.waypoints().all(|waypoint| {
                        waypoint.entry_cause() == UnitEntryCause::FrontlineDeployment
                            && self.control_at(waypoint.coordinate())
                                == Some(TerritorialControl::Controlled(request.issuing_faction))
                    })
            };
            if !valid_order {
                return Err(RelocationRejection::UnsafeAppend);
            }
            origins.insert(id, participant.destination);
        }
        Ok(origins)
    }

    pub(in crate::state) fn admit_formation_march(
        &mut self,
        review: &FormationMarchReview,
    ) -> RelocationCommandResult {
        self.admit_march(review, false)
    }

    pub(in crate::state) fn admit_formation_march_append(
        &mut self,
        review: &FormationMarchReview,
    ) -> RelocationCommandResult {
        self.admit_march(review, true)
    }

    fn admit_march(
        &mut self,
        review: &FormationMarchReview,
        append: bool,
    ) -> RelocationCommandResult {
        let preview = &review.preview;
        let fresh = match self.preview_march(preview.request, append, false) {
            Ok(value) => value,
            Err(reason) => return RelocationCommandResult::Rejected(reason),
        };
        if fresh.preview.headquarters != preview.headquarters
            || fresh.preview.membership != preview.membership
        {
            return RelocationCommandResult::Rejected(RelocationRejection::MembershipChanged);
        }
        // Candidate counts and routing observations cannot decide acceptance.
        if fresh.preview.participants != preview.participants
            || fresh.preview.areas != preview.areas
            || fresh.preview.order_revisions != preview.order_revisions
            || fresh.excluded != review.excluded
        {
            return RelocationCommandResult::Rejected(RelocationRejection::PreviewChanged);
        }
        self.install_formation_relocation(fresh.preview, &fresh.excluded, append)
    }

    pub(super) fn march_exclusion(
        &self,
        unit_id: UnitId,
        faction: FactionId,
        formation: FormationId,
    ) -> Option<RelocationExclusionReason> {
        self.march_exclusion_for(unit_id, faction, formation, false)
    }

    pub(super) fn march_exclusion_for(
        &self,
        unit_id: UnitId,
        faction: FactionId,
        formation: FormationId,
        player: bool,
    ) -> Option<RelocationExclusionReason> {
        use RelocationExclusionReason as Reason;
        let Some(unit) = self.unit(unit_id).filter(|unit| unit.faction() == faction) else {
            return Some(Reason::Unavailable);
        };
        if self.engagement_for_unit(unit_id).is_some() {
            return Some(Reason::Engaged);
        }
        if unit.disposition() != UnitDisposition::Active
            // Newly raised Corps and Army command posts can be active with
            // zero Battalion combat strength while their staff is filled.
            || (unit.strength().value() == 0 && (!player || unit.role() != UnitRole::Headquarters))
            || (unit.role() == UnitRole::Battalion && !unit.is_organised_combat_unit())
        {
            return Some(Reason::Unavailable);
        }
        let owned = self.relocation_owner(unit_id);
        let replaceable = owned
            .and_then(|id| self.relocation_plan(id))
            .is_some_and(|plan| {
                let prior = plan.preview.request;
                prior.formation == formation
                    || (player
                        && prior.issuing_faction == faction
                        && self.oob.is_effective_ancestor_of(
                            formation,
                            prior.formation,
                            self.clock.elapsed(),
                        )
                        && self.relocation_member_remains_authorised(plan, unit_id))
            });
        if owned.is_some() && !replaceable {
            return Some(Reason::ExistingRelocation);
        }
        if self.encounter_commander_protects_unit(unit_id) {
            return Some(Reason::EncounterDuty);
        }
        if (self.defensive_manual(unit_id) && !replaceable)
            || self.destination_intent(unit_id).is_some_and(|intent| {
                intent.status().is_active()
                    && matches!(
                        intent.source(),
                        DestinationIntentSource::Direct | DestinationIntentSource::GroupArea
                    )
            })
        {
            return Some(Reason::ManualOrder);
        }
        if self.mission_owns_unit(unit_id) {
            return Some(Reason::FrontageMission);
        }
        if self.offensive.controllers.contains_key(&unit_id) {
            return Some(Reason::OffensiveDuty);
        }
        if self.command.reserve_by_unit.contains_key(&unit_id) {
            return Some(Reason::ReserveDuty);
        }
        if let Some(source) = self.front_line_assignment_by_unit.get(&unit_id).copied() {
            if self.defensive_holds_unit(source, unit_id) {
                return Some(Reason::DefensiveDuty);
            }
            if self.front_line_order(source).is_some_and(|line| {
                let deployment = line.deployment();
                deployment
                    .assignments()
                    .binary_search_by_key(&unit_id, |assignment| assignment.unit_id())
                    .is_ok()
                    || deployment
                        .route_waiting_unit_ids()
                        .binary_search(&unit_id)
                        .is_ok()
            }) {
                return Some(Reason::FrontlineDuty);
            }
        }
        if self.destination_intent(unit_id).is_some_and(|intent| {
            intent.status().is_active()
                && matches!(
                    intent.source(),
                    DestinationIntentSource::OffensivePlan { .. }
                )
        }) {
            return Some(Reason::OffensiveDuty);
        }
        self.order(unit_id)
            .filter(|order| order.status().is_active())
            .and_then(|order| match order.source() {
                MovementPlanSource::Direct | MovementPlanSource::GroupArea => {
                    Some(Reason::ManualOrder)
                }
                MovementPlanSource::FrontLine { .. } => Some(Reason::FrontlineDuty),
                MovementPlanSource::OffensivePlan { .. } => Some(Reason::OffensiveDuty),
                MovementPlanSource::DefensiveResponse { .. }
                | MovementPlanSource::ObjectiveHold { .. }
                | MovementPlanSource::Fallback { .. } => Some(Reason::DefensiveDuty),
                MovementPlanSource::OperationalReserve { .. } => Some(Reason::ReserveDuty),
                MovementPlanSource::FormationRelocation { .. } if replaceable => None,
                MovementPlanSource::FormationRelocation { .. } => Some(Reason::ExistingRelocation),
                MovementPlanSource::FrontageMission { .. } => Some(Reason::FrontageMission),
                // Rear automatic positioning follows the new player lease; an
                // HQ's own manual route or combat is protected above.
                MovementPlanSource::HeadquartersPositioning { .. } => None,
            })
    }
}
