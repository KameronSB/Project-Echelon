//! Player march orders may release routine duty, but admission remains atomic.
use super::*;

impl GameState {
    /// Review movement and all releases against the same unpublished state.
    pub fn preview_player_march(
        &self,
        request: RelocationRequest,
        append: bool,
    ) -> Result<PlayerMarchReview, RelocationRejection> {
        self.prepare_player_march(request, append)
            .map(|(review, _)| review)
    }

    pub(super) fn prepare_player_march(
        &self,
        request: RelocationRequest,
        append: bool,
    ) -> Result<(PlayerMarchReview, Option<Self>), RelocationRejection> {
        use RelocationRejection as Reject;
        let (_, membership) = self.relocation_membership(request)?;
        let units: BTreeSet<_> = membership
            .iter()
            .flat_map(|m| m.unit.into_iter().chain(m.headquarters))
            .collect();
        let withdrawal = self
            .operation_source_for(request.formation)
            .filter(|_| self.can_amend_operation(request.formation, false));
        // Only the owner can pause its ordinary offensive. Delegated plans
        // require the responsible Army and a point objective has its own
        // lifecycle. Pause preserves failed contact and the original roster.
        let mut pause_offensive = None;
        if let Some(line) = self.front_line_order_for_formation(request.formation) {
            let source = line.id();
            if self
                .objective_for_source(source)
                .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
            {
                return Err(Reject::WithdrawalRequired(
                    "Clear the capture or hold objective first.".into(),
                ));
            }
            if let Some(plan) = self.offensive_plan_for_source(source)
                && plan.execution.phase == crate::OffensiveExecutionPhase::Active
                && withdrawal.is_none()
            {
                if self.delegating_army_source(source).is_some()
                    || self.army_delegation(source).is_some()
                    || plan.execution.participants.iter().any(|p| {
                        self.engagement_for_unit(p.unit_id).is_some() || !units.contains(&p.unit_id)
                    })
                {
                    return Err(Reject::WithdrawalRequired(
                        "Resolve combat or pause the responsible higher operation first.".into(),
                    ));
                }
                pause_offensive = Some((plan.id, plan.revision));
            }
        }
        // A whole reserve designation can be released, including a player
        // designation after confirmation. Leave others' partial groups alone.
        let mut reserve_releases = Vec::new();
        let groups: BTreeSet<_> = units
            .iter()
            .filter_map(|id| self.command.reserve_by_unit.get(id).copied())
            .collect();
        for group in groups {
            let Some(reserve) = self.reserve_formation(group) else {
                continue;
            };
            if reserve.participants.is_subset(&units)
                && reserve.participants.iter().all(|id| {
                    self.engagement_for_unit(*id).is_none()
                        && !self.defensive_manual(*id)
                        && !self.mission_owns_unit(*id)
                })
                && (!self.countries.explicit
                    || self.command_formation_country(reserve.owner)
                        == self.command_formation_country(request.formation))
            {
                reserve_releases.push((reserve.owner, group));
            }
        }
        if append
            && (withdrawal.is_some() || pause_offensive.is_some() || !reserve_releases.is_empty())
        {
            return Err(Reject::UnsafeAppend);
        }
        let mut candidate =
            if withdrawal.is_some() || pause_offensive.is_some() || !reserve_releases.is_empty() {
                Some(self.clone())
            } else {
                None
            };
        let mut withdrawal_review = None;
        if let Some(candidate) = &mut candidate {
            if let Some((id, _)) = pause_offensive
                && !matches!(candidate.set_offensive_execution(request.issuing_faction, id, crate::OffensiveExecutionAction::Pause),
                    crate::OffensivePlanCommandResult::ExecutionChanged(changed) if changed == id)
            {
                return Err(Reject::PreviewChanged);
            }
            for &(owner, group) in &reserve_releases {
                if !matches!(
                    candidate.set_reserve_formation(request.issuing_faction, owner, group, false),
                    crate::ReserveFormationResult::Removed(id) if id == group
                ) {
                    return Err(Reject::WithdrawalRequired(
                        "Release the reserve through its current owner.".into(),
                    ));
                }
            }
            if let Some(source) = withdrawal {
                // Use the same complete reviewed handoff as Leave Frontline,
                // without publishing a pending request or a premature release.
                let country = candidate
                    .command_formation_country(request.formation)
                    .ok_or_else(|| {
                        Reject::WithdrawalRequired(
                            "The formation has no country command authority.".into(),
                        )
                    })?;
                let handoff = candidate
                    .preview_handoff(
                        country,
                        &[request.formation],
                        crate::HandoffAction::Withdraw(source),
                    )
                    .map_err(|reason| Reject::WithdrawalRequired(reason.to_string()))?;
                if let Some(wait) = handoff.waiting {
                    return Err(Reject::WithdrawalRequired(wait.to_string()));
                }
                match candidate.admit_handoff(Some(country), &handoff) {
                    crate::HandoffResult::Completed(_) => withdrawal_review = Some(handoff),
                    crate::HandoffResult::Rejected(reason) => {
                        return Err(Reject::WithdrawalRequired(reason.to_string()));
                    }
                    crate::HandoffResult::Pending(_, wait) => {
                        return Err(Reject::WithdrawalRequired(wait.to_string()));
                    }
                    crate::HandoffResult::Cancelled(_) => return Err(Reject::PreviewChanged),
                }
            }
        }
        let planning = candidate.as_ref().unwrap_or(self);
        let march = planning.preview_march(request, append, true)?;
        let assigned: BTreeSet<_> = march
            .preview
            .participants
            .iter()
            .map(|p| p.unit_id)
            .collect();
        // A reserve release is a coherent transaction, never an accidental
        // release for members excluded by a later route or readiness check.
        for &(_, group) in &reserve_releases {
            if self
                .reserve_formation(group)
                .is_some_and(|r| !r.participants.is_subset(&assigned))
            {
                return Err(Reject::WithdrawalRequired("Some members of the reserve cannot march. Resolve their duties before releasing the designation.".into()));
            }
        }
        let battalions = units
            .iter()
            .filter(|id| {
                self.unit(**id)
                    .is_some_and(|u| u.role() == UnitRole::Battalion && u.is_on_map())
            })
            .count();
        let mobile = march
            .preview
            .participants
            .iter()
            .filter(|p| p.role == UnitRole::Battalion)
            .count();
        if mobile.saturating_mul(2) < battalions {
            return Err(Reject::InsufficientMarchParticipants {
                mobile,
                total: battalions,
                excluded: march.excluded,
            });
        }
        // Withdrawing from an unrelated ancestor's retained line (for example,
        // an organic Regiment under a Division) is only safe while the rest of
        // that responsibility retains both physical coverage and combat power.
        let mut inherited = BTreeMap::<FrontLineOrderId, BTreeSet<UnitId>>::new();
        for id in &assigned {
            if let Some(&source) = planning.front_line_assignment_by_unit.get(id)
                && planning.front_line_order(source).is_some_and(|line| {
                    let owner = line.commanding_formation();
                    owner != request.formation
                        && !planning.oob.is_effective_ancestor_of(
                            request.formation,
                            owner,
                            planning.clock.elapsed(),
                        )
                })
            {
                inherited.entry(source).or_default().insert(*id);
            }
        }
        if inherited
            .iter()
            .any(|(&source, donors)| !planning.coverage_donors_are_safe(source, donors))
        {
            return Err(Reject::WithdrawalRequired("Provide replacement coverage or review Leave Frontline before moving this command.".into()));
        }
        let released_duties = if append {
            Vec::new()
        } else {
            march
                .preview
                .participants
                .iter()
                .filter_map(|p| {
                    // An accepted higher-command replacement may supersede a
                    // routine subordinate march or completed assembly hold.
                    // Preserve this release in the ordinary player review.
                    if self
                        .relocation_owner(p.unit_id)
                        .and_then(|id| self.relocation_plan(id))
                        .is_some_and(|prior| prior.preview.request.formation != request.formation)
                    {
                        return Some(RelocationExclusion {
                            unit_id: p.unit_id,
                            origin: Some(p.origin),
                            reason: RelocationExclusionReason::ExistingRelocation,
                        });
                    }
                    let reason = self.march_exclusion_for(
                        p.unit_id,
                        request.issuing_faction,
                        request.formation,
                        true,
                    )?;
                    matches!(
                        reason,
                        RelocationExclusionReason::FrontlineDuty
                            | RelocationExclusionReason::DefensiveDuty
                            | RelocationExclusionReason::ReserveDuty
                            | RelocationExclusionReason::OffensiveDuty
                    )
                    .then_some(RelocationExclusion {
                        unit_id: p.unit_id,
                        origin: Some(p.origin),
                        reason,
                    })
                })
                .collect()
        };
        let reserve_revisions = reserve_releases
            .iter()
            .filter_map(|&(_, group)| {
                self.reserve_formation(group)
                    .map(|reserve| (group, reserve.revision))
            })
            .collect();
        let frontline_revisions = released_duties
            .iter()
            .filter_map(|p| self.front_line_assignment_by_unit.get(&p.unit_id).copied())
            .chain(withdrawal)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|id| {
                self.front_line_order(id)
                    .map(|line| (id, line.revision(), line.participation_revision()))
            })
            .collect();
        Ok((
            PlayerMarchReview {
                march,
                append,
                withdrawal,
                pause_offensive,
                reserve_releases,
                released_duties,
                withdrawal_review,
                reserve_revisions,
                frontline_revisions,
            },
            candidate,
        ))
    }

    pub(in crate::state) fn admit_player_march(
        &mut self,
        review: &PlayerMarchReview,
    ) -> RelocationCommandResult {
        let (fresh, candidate) =
            match self.prepare_player_march(review.march.preview.request, review.append) {
                Ok(value) => value,
                Err(reason) => return RelocationCommandResult::Rejected(reason),
            };
        if review.march.preview.headquarters != fresh.march.preview.headquarters
            || review.march.preview.membership != fresh.march.preview.membership
        {
            return RelocationCommandResult::Rejected(RelocationRejection::MembershipChanged);
        }
        if review.march.preview.participants != fresh.march.preview.participants
            || review.march.preview.areas != fresh.march.preview.areas
            || review.march.preview.order_revisions != fresh.march.preview.order_revisions
            || review.march.excluded != fresh.march.excluded
            || review.withdrawal != fresh.withdrawal
            || review.pause_offensive != fresh.pause_offensive
            || review.reserve_releases != fresh.reserve_releases
            || review.released_duties != fresh.released_duties
            || review.withdrawal_review != fresh.withdrawal_review
            || review.reserve_revisions != fresh.reserve_revisions
            || review.frontline_revisions != fresh.frontline_revisions
        {
            return RelocationCommandResult::Rejected(RelocationRejection::PreviewChanged);
        }
        if let Some(mut candidate) = candidate {
            let result = candidate.install_formation_relocation(
                fresh.march.preview,
                &fresh.march.excluded,
                review.append,
            );
            if matches!(result, RelocationCommandResult::Accepted { .. }) {
                *self = candidate;
            }
            result
        } else {
            self.install_formation_relocation(
                fresh.march.preview,
                &fresh.march.excluded,
                review.append,
            )
        }
    }

    pub(super) fn player_march_exclusion(
        &self,
        unit: UnitId,
        request: RelocationRequest,
    ) -> Option<RelocationExclusionReason> {
        use RelocationExclusionReason as Reason;
        let legacy =
            self.march_exclusion_for(unit, request.issuing_faction, request.formation, true)?;
        // Ordinary assignments and defensive standing/rear reserve positions
        // yield to the retained movement lease. Objective/fallback, local
        // missions, relief commitments and combat are still protected.
        match legacy {
            Reason::FrontlineDuty => None,
            Reason::DefensiveDuty => {
                let source = self.front_line_assignment_by_unit.get(&unit).copied();
                let protected = source.is_none_or(|source| {
                    self.objective_holds_unit(source, unit)
                        || self.fallback_holds_unit(source, unit)
                        || self.defensive.records.get(&source).is_some_and(|r| {
                            r.missions.contains_key(&unit)
                                || r.retained_until.contains_key(&unit)
                                || r.active_responses
                                    .iter()
                                    .filter_map(|id| r.responses.get(id))
                                    .any(|r| {
                                        r.units.contains(&unit) || r.relieved_unit == Some(unit)
                                    })
                        })
                });
                protected.then_some(legacy)
            }
            _ => Some(legacy),
        }
    }
}
