//! Reviewed changes are committed once, after all affected operations reconcile.
//! A pending review reserves no command authority and runs no solver between retries.
use super::personnel_command::legal_command_attachment;
use super::*;
use crate::handoff::{
    HandoffAction as Action, HandoffRejection as Reject, HandoffResult as Outcome, *,
};
use crate::{CountryId, OffensiveExecutionPhase as Phase, OffensiveParticipantStatus};

mod rapid;
mod review;
#[cfg(test)]
mod tests;

impl GameState {
    pub(super) fn branch_handoff_pending(&self, id: FormationId) -> bool {
        let tick = self.clock.elapsed();
        self.pending_handoffs().any(|record| {
            record.preview.formations.iter().any(|&other| {
                other == id
                    || self.oob.is_effective_ancestor_of(other, id, tick)
                    || self.oob.is_effective_ancestor_of(id, other, tick)
            })
        })
    }

    /// Reporting changes also protect the receiver of an already pending
    /// transaction, including an organic parent suppressed by independence.
    pub(super) fn pending_handoff_overlaps_branch(
        &self,
        root: FormationId,
        except: Option<u64>,
    ) -> bool {
        let now = self.clock.elapsed();
        let overlaps = |other| {
            root == other
                || self.oob.is_effective_ancestor_of(root, other, now)
                || self.oob.is_effective_ancestor_of(other, root, now)
        };
        self.pending_handoffs().any(|record| {
            if Some(record.id) == except {
                return false;
            }
            let preview = &record.preview;
            let source = match preview.action {
                Action::Join(source) | Action::Withdraw(source) | Action::LeaveOwned(source) => {
                    self.front_line_order(source)
                        .map(FrontLineOrder::commanding_formation)
                }
                _ => None,
            };
            preview
                .formations
                .iter()
                .copied()
                .chain(preview.formations.iter().filter_map(|&id| {
                    preview.destination_for(id).or_else(|| {
                        if preview.action == Action::Organic {
                            self.oob.administrative_parent(id).map(FormationRecord::id)
                        } else {
                            None
                        }
                    })
                }))
                .chain(source)
                .any(overlaps)
        })
    }

    pub fn handoff_revision(&self) -> u64 {
        self.handoffs.revision
    }
    pub fn handoff_for(&self, formation: FormationId) -> Option<&HandoffRecord> {
        self.handoffs
            .records
            .values()
            .rev()
            .find(|r| r.preview.formations.contains(&formation))
    }
    pub fn handoff(&self, id: u64) -> Option<&HandoffRecord> {
        self.handoffs.records.get(&id)
    }
    pub fn pending_handoffs(&self) -> impl Iterator<Item = &HandoffRecord> {
        self.handoffs
            .records
            .values()
            .filter(|r| matches!(r.status, HandoffStatus::Waiting(_)))
    }

    pub(super) fn admit_handoff(
        &mut self,
        actor: Option<CountryId>,
        preview: &HandoffPreview,
    ) -> Outcome {
        if actor != Some(preview.country) {
            return Outcome::Rejected(Reject::Authority);
        }
        match self.preview_handoff(preview.country, &preview.formations, preview.action) {
            Ok(current) if current == *preview => (),
            Err(reason) => return Outcome::Rejected(reason),
            _ => return Outcome::Rejected(Reject::Stale),
        }
        let requested = self.clock.elapsed();
        let (Some(id), Some(deadline)) = (
            self.handoffs.revision.checked_add(1),
            requested.value().checked_add(TIMEOUT),
        ) else {
            return Outcome::Rejected(Reject::Capacity);
        };
        let (status, result) = if let Some(wait) = preview.waiting {
            if self.pending_handoffs().count() >= MAX_PENDING {
                return Outcome::Rejected(Reject::Capacity);
            }
            (HandoffStatus::Waiting(wait), Outcome::Pending(id, wait))
        } else {
            if let Err(reason) = self.commit_handoff(preview) {
                return Outcome::Rejected(reason);
            }
            (HandoffStatus::Completed, Outcome::Completed(id))
        };
        if self.handoffs.records.len() >= MAX_HISTORY
            && let Some(oldest) = self
                .handoffs
                .records
                .values()
                .find(|r| !matches!(r.status, HandoffStatus::Waiting(_)))
                .map(|r| r.id)
        {
            self.handoffs.records.remove(&oldest);
        }
        self.handoffs.revision = id;
        self.handoffs.records.insert(
            id,
            HandoffRecord {
                id,
                preview: preview.clone(),
                status: status.clone(),
                requested,
                next_check: SimTick::new(requested.value() + RETRY),
                deadline: SimTick::new(deadline),
            },
        );
        if status == HandoffStatus::Completed {
            self.finish_reporting_transfer(preview);
        } else {
            // A waiting branch is ineligible even before its parent changes.
            self.refresh_fire_support_membership();
        }
        result
    }

    fn finish_reporting_transfer(&mut self, p: &HandoffPreview) {
        if matches!(
            p.action,
            Action::ReportTo(_)
                | Action::ReportToArmy { .. }
                | Action::ReportAndJoin { .. }
                | Action::Organic
        ) {
            self.retire_empty_sources(p.parents.iter().flatten().copied().collect());
        }
    }

    pub(super) fn cancel_handoff(&mut self, actor: Option<CountryId>, id: u64) -> Outcome {
        let Some(record) = self.handoffs.records.get_mut(&id) else {
            return Outcome::Rejected(Reject::Stale);
        };
        if actor != Some(record.preview.country) {
            return Outcome::Rejected(Reject::Authority);
        }
        if !matches!(record.status, HandoffStatus::Waiting(_)) {
            return Outcome::Rejected(Reject::Stale);
        }
        record.status = HandoffStatus::Cancelled;
        self.handoffs.revision = self.handoffs.revision.saturating_add(1);
        Outcome::Cancelled(id)
    }

    pub(super) fn process_handoffs(&mut self) -> Vec<UnitId> {
        let now = self.clock.elapsed();
        let due: Vec<_> = self
            .pending_handoffs()
            .filter(|r| r.next_check <= now)
            .cloned()
            .collect();
        let mut changed = Vec::new();
        for request in due {
            let p = &request.preview;
            let status = if now >= request.deadline {
                HandoffStatus::Rejected(Reject::Expired)
            } else {
                match self.review_handoff(p.country, &p.formations, p.action, Some(request.id)) {
                    Err(reason) => HandoffStatus::Rejected(reason),
                    Ok(current)
                        if current.parents != p.parents
                            || current.members != p.members
                            || current.responsibilities != p.responsibilities
                            || current.faction != p.faction =>
                    {
                        HandoffStatus::Rejected(Reject::Stale)
                    }
                    Ok(current) => {
                        if let Some(wait) = current.waiting {
                            HandoffStatus::Waiting(wait)
                        } else {
                            match self.commit_handoff(&current) {
                                Ok(()) => {
                                    changed.extend_from_slice(&current.members);
                                    HandoffStatus::Completed
                                }
                                Err(reason) => HandoffStatus::Rejected(reason),
                            }
                        }
                    }
                }
            };
            if let Some(record) = self.handoffs.records.get_mut(&request.id) {
                if status != record.status {
                    self.handoffs.revision = self.handoffs.revision.saturating_add(1);
                }
                record.status = status.clone();
                if matches!(record.status, HandoffStatus::Waiting(_)) {
                    record.next_check = SimTick::new(
                        now.value()
                            .saturating_add(RETRY)
                            .min(record.deadline.value()),
                    );
                }
            }
            if status == HandoffStatus::Completed {
                self.finish_reporting_transfer(p);
            }
        }
        changed
    }

    fn commit_handoff(&mut self, p: &HandoffPreview) -> Result<(), Reject> {
        // No release, graph write or allocator advance is observable before all
        // sector/participant checks and the resulting hierarchy have succeeded.
        let mut candidate = self.clone();
        if matches!(p.action, Action::Join(_) | Action::ReportAndJoin { .. }) {
            for &formation in &p.formations {
                let units = candidate.review_frontline_marches(formation).map_err(|_| {
                    Reject::Geometry(
                        "Resolve the higher or protected march before joining this frontage."
                            .into(),
                    )
                })?;
                candidate.release_frontline_marches(units);
            }
        }
        if let Action::LeaveOwned(order_id) = p.action {
            let command = GameCommand::DeleteFrontLineOrder {
                issuing_faction: p.faction,
                order_id,
            };
            let result = candidate.army_command(&command).unwrap_or_else(|| {
                CommandResult::FrontLineOrder(
                    candidate.delete_front_line_order(p.faction, order_id),
                )
            });
            if !matches!(
                result,
                CommandResult::FrontLineOrder(FrontLineCommandResult::Deleted { .. })
            ) {
                return Err(Reject::Conflict);
            }
        }
        for &id in &p.formations {
            let (source, join) = match p.action {
                Action::LeaveOwned(_) => continue,
                Action::ReportAndJoin { source, .. }
                    if candidate.operation_source_for(id) == Some(source) =>
                {
                    continue;
                }
                Action::Join(source) => (source, true),
                Action::Withdraw(source) => (source, false),
                _ => match candidate.operation_source_for(id) {
                    Some(source) if candidate.admitted(source, id) => (source, false),
                    _ => continue,
                },
            };
            if candidate.army_delegation(source).is_some() {
                candidate.amend_army_sector(source, id, join)
            } else {
                candidate.amend_operation_participation(source, id, join)
            }
            .map_err(|reason| Reject::Geometry(reason.into()))?;
        }
        if !matches!(
            p.action,
            Action::Join(_) | Action::Withdraw(_) | Action::LeaveOwned(_)
        ) {
            let targets = candidate.handoff_targets(p.action, &p.formations)?;
            let edges: Vec<_> = p
                .formations
                .iter()
                .copied()
                .zip(targets)
                .filter(|(id, target)| {
                    candidate
                        .oob
                        .effective_parent(*id, candidate.clock.elapsed())
                        .map(FormationRecord::id)
                        != *target
                })
                .collect();
            if !edges.is_empty() {
                candidate.publish_transfer_edges(&edges).map_err(|_| {
                Reject::Geometry(
                    "The resulting hierarchy is invalid. Review assignments and available capacity.".into(),
                )
            })?;
            }
            candidate.reconcile_handoff_relocations(&p.formations);
            if let Action::ReportAndJoin { source, .. } = p.action {
                for &id in &p.formations {
                    if candidate.army_delegation(source).is_some() {
                        candidate.amend_army_sector(source, id, true)
                    } else {
                        candidate.amend_operation_participation(source, id, true)
                    }
                    .map_err(|reason| Reject::Geometry(reason.into()))?;
                }
            }
        }
        candidate.handoffs.generation = candidate.handoffs.generation.saturating_add(1);
        *self = candidate;
        Ok(())
    }

    pub(crate) fn validate_handoffs(&self) -> Result<(), String> {
        self.handoffs.validate_bounds(self.clock.elapsed())?;
        if self.handoffs.is_pristine() {
            return Ok(());
        }
        if !self.command_personnel.enabled
            || self.handoffs.records.is_empty()
            || self
                .handoffs
                .independence
                .0
                .keys()
                .any(|&id| self.oob.administrative_parent(id).is_none())
        {
            return Err("invalid independence history".into());
        }
        for record in self.handoffs.records.values() {
            let p = &record.preview;
            let same_faction = |id| {
                self.oob
                    .formation(id)
                    .is_some_and(|f| f.faction() == p.faction)
            };
            if self
                .country(p.country)
                .is_none_or(|c| c.faction != p.faction)
                || !p.formations.iter().copied().all(same_faction)
                || !p.parents.iter().flatten().copied().all(same_faction)
                || matches!(p.action,Action::ReportTo(target) | Action::ReportAndJoin { superior: target, .. } if !same_faction(target))
                || matches!(p.action, Action::ReportToArmy { army, destinations }
                    if !same_faction(army)
                        || !destinations.iter().take(p.formations.len()).copied().all(same_faction)
                        || destinations.iter().skip(p.formations.len()).any(|&id| id != army))
                || p.members
                    .iter()
                    .any(|&unit| self.unit_country(unit) != Some(p.country))
            {
                return Err("invalid handoff authority".into());
            }
        }
        Ok(())
    }
}
