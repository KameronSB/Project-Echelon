//! Reviewed march admission preserves existing duties and manual authority.
use super::*;

impl GameState {
    /// Prepares a bounded assembly proposal and records why other members stay.
    /// The review reserves no routes, capacity, or command authority.
    pub fn preview_formation_march(
        &self,
        request: RelocationRequest,
    ) -> Result<FormationMarchReview, RelocationRejection> {
        if self.oob.formation(request.formation).is_some_and(|record| {
            record.faction() == request.issuing_faction && record.kind() != FormationKind::Division
        }) {
            return Err(RelocationRejection::MarchRequiresDivision);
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
        if roster.len() > RELOCATION_MAX_PARTICIPANTS {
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
            } else {
                self.march_exclusion(unit_id, request.issuing_faction)
            };
            if let Some(reason) = reason {
                if unit_id == headquarters {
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

        let deployment = self.plan_formation_march_deployment(request, headquarters, &eligible)?;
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

    pub(in crate::state) fn admit_formation_march(
        &mut self,
        review: &FormationMarchReview,
    ) -> RelocationCommandResult {
        let preview = &review.preview;
        let fresh = match self.preview_formation_march(preview.request) {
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
        self.install_formation_relocation(fresh.preview, &fresh.excluded)
    }

    fn march_exclusion(
        &self,
        unit_id: UnitId,
        faction: FactionId,
    ) -> Option<RelocationExclusionReason> {
        use RelocationExclusionReason as Reason;
        let Some(unit) = self.unit(unit_id).filter(|unit| unit.faction() == faction) else {
            return Some(Reason::Unavailable);
        };
        if self.engagement_for_unit(unit_id).is_some() {
            return Some(Reason::Engaged);
        }
        if unit.disposition() != UnitDisposition::Active
            || unit.strength().value() == 0
            || (unit.role() == UnitRole::Battalion && !unit.is_organised_combat_unit())
        {
            return Some(Reason::Unavailable);
        }
        if self.relocation_owner(unit_id).is_some() {
            return Some(Reason::ExistingRelocation);
        }
        if self.encounter_commander_protects_unit(unit_id) {
            return Some(Reason::EncounterDuty);
        }
        if self.defensive_manual(unit_id) {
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
                MovementPlanSource::FormationRelocation { .. } => Some(Reason::ExistingRelocation),
                MovementPlanSource::FrontageMission { .. } => Some(Reason::FrontageMission),
                // Rear automatic positioning follows the new player lease; an
                // HQ's own manual route or combat is protected above.
                MovementPlanSource::HeadquartersPositioning { .. } => None,
            })
    }
}
