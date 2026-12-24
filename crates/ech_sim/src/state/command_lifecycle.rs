//! Retire only sources of completed permanent reporting changes. A command
//! without ready Battalions can still own children, a mission or a pending move.
use super::*;
use crate::{CountryId, OfficerStatus};

#[derive(Clone, Debug, Default, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CommandLifecycle {
    retained: BTreeSet<FormationId>,
    // Delivery history is gross. Returned stock credits the same country
    // independently of rolling production and delivery statistics.
    pub(crate) returned_supply: BTreeMap<CountryId, u64>,
}
impl GameState {
    pub(crate) fn validate_lifecycle(&self, oob: &OrderOfBattle) -> Result<(), String> {
        let runtime = |f: &FormationRecord| {
            f.is_runtime_created()
                && matches!(
                    f.kind(),
                    FormationKind::ArmyCorps | FormationKind::Army | FormationKind::ArmyGroup
                )
                && f.hq_unit().is_some()
        };
        if oob.formations().any(|f| {
            !f.is_active()
                && runtime(f)
                && f.hq_unit()
                    .and_then(|id| self.unit(id))
                    .is_none_or(|u| u.disposition() != UnitDisposition::Disbanded)
        }) || self.lifecycle.retained.iter().any(|&id| {
            oob.formation(id)
                .is_none_or(|f| !f.is_active() || !runtime(f))
        }) || self
            .units()
            .filter(|u| u.disposition() == UnitDisposition::Disbanded)
            .any(|u| {
                oob.hq_formation_for_unit(u.id()).is_none_or(|f| {
                    f.is_active()
                        || !runtime(f)
                        || oob
                            .current_children(f.id(), self.clock.elapsed())
                            .any(FormationRecord::is_active)
                })
            })
        {
            return Err("invalid retained command or retired headquarters".into());
        }
        Ok(())
    }

    #[must_use]
    pub fn command_retained(&self, formation: FormationId) -> bool {
        self.lifecycle.retained.contains(&formation)
    }

    /// Only live, runtime higher commands with a dedicated HQ are disposable.
    #[must_use]
    pub fn can_retain_command(&self, id: FormationId) -> bool {
        self.oob.formation(id).is_some_and(|f| {
            f.is_active()
                && f.is_runtime_created()
                && matches!(
                    f.kind(),
                    FormationKind::ArmyCorps | FormationKind::Army | FormationKind::ArmyGroup
                )
                && f.hq_unit()
                    .and_then(|hq| self.unit(hq))
                    .is_some_and(Unit::is_on_map)
        })
    }

    /// Shared player preflight and authoritative guard. A timed reassignment
    /// or explicit independent interval still has a home to return to.
    pub fn can_disband_empty_command(&self, id: FormationId) -> Result<(), String> {
        if !self.can_retain_command(id) {
            return Err("Select a live player-created Corps, Army or Army Group.".into());
        }
        if self.command_retained(id) || self.formation_kept_independent(id) {
            return Err("Release retention before disbanding.".into());
        }
        let now = self.clock.elapsed();
        if self
            .oob
            .current_children(id, now)
            .any(FormationRecord::is_active)
        {
            return Err("Transfer all reporting formations first.".into());
        }
        let hq = self
            .oob
            .formation(id)
            .and_then(FormationRecord::hq_unit)
            .ok_or("Missing headquarters")?;
        if self.oob.children(id).any(|f| {
            f.is_active()
                && self
                    .oob
                    .active_operational_assignment(f.id(), now)
                    .is_none_or(|a| a.expiry_tick.is_some())
        }) || self
            .oob
            .definition()
            .operational_assignments
            .iter()
            .any(|a| {
                (a.assignee == id || a.operational_parent == id)
                    && (a.effective_tick > now || a.expiry_tick.is_some_and(|expiry| expiry >= now))
            })
            || self
                .battle_groups()
                .any(|g| g.host == id || g.loans.iter().any(|loan| loan.source_parent == id))
            || self
                .oob
                .headquarters_supported_formations(hq)
                .any(|f| f.id() != id && f.is_active())
        {
            return Err(
                "A temporary assignment, return or shared HQ still depends on this command.".into(),
            );
        }
        if self.pending_handoff_overlaps_branch(id, None)
            || self
                .pending_handoffs()
                .any(|r| r.preview.parents.contains(&Some(id)))
            || self.formation_has_operational_conflict(id)
            || self.command_has_retained_orders(id)
            || self.relocation_owner(hq).is_some()
            || self.formation_relocation(id).is_some_and(|p| {
                p.participants
                    .iter()
                    .any(|u| self.relocation_owner(u.unit_id) == Some(p.id))
            })
            || self.engagements.contains_key(&hq)
            || self.transport.active(hq)
            || self
                .opponent()
                .is_some_and(|o| o.army == Some(id) || o.corps.contains(&id))
        {
            return Err("Resolve the pending handoff, operation or HQ transit first.".into());
        }
        Ok(())
    }

    pub(super) fn command_lifecycle_action(
        &mut self,
        actor: Option<CountryId>,
        formation: FormationId,
        retention: Option<bool>,
    ) -> CommandResult {
        if actor.is_none()
            || actor != self.command_formation_country(formation)
            || !self.can_retain_command(formation)
        {
            return CommandResult::CommandLifecycleRejected(
                "Select a live higher command owned by your country.".into(),
            );
        }
        if let Some(retain) = retention {
            if retain {
                self.lifecycle.retained.insert(formation);
            } else {
                self.lifecycle.retained.remove(&formation);
            }
            self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
            return CommandResult::CommandRetentionSet { formation, retain };
        }
        if let Err(e) = self.can_disband_empty_command(formation) {
            return CommandResult::CommandLifecycleRejected(e);
        }
        self.retire_empty_sources(BTreeSet::from([formation]));
        CommandResult::EmptyCommandDisbanded { formation }
    }

    /// Follow only now-vacant ancestors of completed transfers. Historical
    /// identities survive for orders, appointments and reviewed handoffs.
    pub(super) fn retire_empty_sources(&mut self, mut pending: BTreeSet<FormationId>) {
        let mut changed = false;
        while let Some(id) = pending.pop_first() {
            if self.can_disband_empty_command(id).is_err() {
                continue;
            }
            let Some(hq) = self.oob.formation(id).and_then(FormationRecord::hq_unit) else {
                continue;
            };
            if let Some(parent) = self.oob.effective_parent(id, self.clock.elapsed()) {
                pending.insert(parent.id());
            }
            self.oob.retire_command(id);
            self.command_personnel.retained_independent.remove(&id);
            self.transport.clear(hq);
            self.remove_unit_from_map(hq, true);
            self.headquarters_positioning_outcomes.remove(&id);
            changed = true;
        }
        if changed {
            self.oob_structure_revision = self.oob_structure_revision.saturating_add(1);
            self.operational_membership_revision =
                self.operational_membership_revision.saturating_add(1);
            self.command_personnel.revision = self.command_personnel.revision.saturating_add(1);
            self.refresh_command_graph();
            self.refresh_operational_summaries();
            self.refresh_intelligence_hierarchy();
            self.force_policy.retain_commands(&self.oob);
        }
    }

    pub(super) fn return_hq_resources(&mut self, hq: UnitId) {
        let Some(country) = self.unit_country(hq) else {
            return;
        };
        if let Some(ids) = self.command_personnel.indexes.by_container.get(&hq) {
            for id in ids {
                if let Some(officer) = self.command_personnel.records.get_mut(id) {
                    officer.formation = None;
                    officer.status = OfficerStatus::Reserve;
                }
            }
        }
        if let (Some(record), Some(account)) = (
            self.personnel.records.get_mut(&hq),
            self.personnel.countries.get_mut(&country),
        ) {
            let staff = std::mem::take(&mut record.actual);
            account.reserves.regular += u64::from(staff.regular);
            account.reserves.ncos += u64::from(staff.ncos);
            account.reserves.officers += u64::from(staff.officers);
            self.personnel.deficits.remove(&hq);
            self.personnel.revision = self.personnel.revision.saturating_add(1);
            self.sync_personnel_unit(hq);
        }
        if self.countries.national_supply
            && let Some(stock) = self.supply.stocks.get_mut(&hq)
            && stock.stock > 0
            && let Some(account) = self.countries.entries.get_mut(&country)
        {
            let credit = u64::from(std::mem::take(&mut stock.stock));
            account.national_supply += credit;
            *self.lifecycle.returned_supply.entry(country).or_default() += credit;
        }
        self.supply
            .rationing_remainders
            .retain(|&(_, unit), _| unit != hq);
    }
}
