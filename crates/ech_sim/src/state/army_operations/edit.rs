//! An authored edit keeps order IDs, participants and operation records in place.
//! The same read-only checks serve the preview and the command. Only confirmation
//! runs projection, deployment and coverage checks on an unpublished candidate.
use super::*;
use crate::{ArmyFrontageStatus, FrontLineRejection as Reject};

impl GameState {
    /// Parent to select when the player picks a delegated Corps sector.
    #[must_use]
    pub fn delegating_army_source(&self, child: FrontLineOrderId) -> Option<FrontLineOrderId> {
        self.command.army_by_child_source.get(&child).copied()
    }

    /// Passive preview of the current boundary, delegation and operation guards.
    /// Final admission also checks the projected result and critical coverage.
    pub fn check_front_line_edit(
        &self,
        issuing_faction: FactionId,
        order_id: FrontLineOrderId,
        edges: &[FrontLineEdge],
    ) -> Result<(), Reject> {
        self.validated_front_line_edit(issuing_faction, order_id, edges)
            .map(drop)
    }

    fn validated_front_line_edit(
        &self,
        faction: FactionId,
        id: FrontLineOrderId,
        edges: &[FrontLineEdge],
    ) -> Result<Vec<FrontLineEdge>, Reject> {
        let line = self.front_line_order(id).ok_or(Reject::UnknownOrder)?;
        if line.owning_faction() != faction {
            return Err(Reject::WrongFaction);
        }
        let owner = line.commanding_formation();
        crate::frontline::validate_owner(self, owner, faction)?;
        if self.delegating_army_source(id).is_some() {
            return Err(Reject::EditArmyMaster);
        }
        let edges = crate::frontline::validate_front_line_edges(self, faction, edges)?;
        if self.edit_conflicts_with_fallback(id)
            || self
                .frontage_missions()
                .any(|mission| mission.request.source == id && mission.status.retains_duty())
        {
            return Err(Reject::ActiveFrontlineDuty);
        }
        // Replacing an open primary cannot implicitly release its containment.
        if self.front_line_topologies.get(&id).is_some_and(|t| {
            t.continuation.len() > 1 || t.components.len() > 1 || t.primary_contact_closed
        }) {
            return Err(Reject::UnsafeFrontageChange);
        }
        if self.is_army(owner) {
            let d = self
                .army_delegation(id)
                .ok_or(Reject::UnsafeFrontageChange)?;
            if d.scope_order.is_empty() || army_frontage_groups(&edges).len() < d.scope_order.len()
            {
                return Err(Reject::InsufficientDelegatedScope);
            }
            if d.children.iter().any(|(&child, &line)| {
                self.oob
                    .effective_parent(child, self.clock.elapsed())
                    .map(FormationRecord::id)
                    != Some(owner)
                    || self.delegating_army_source(line) != Some(id)
            }) {
                return Err(Reject::UnsafeFrontageChange);
            }
        }
        Ok(edges)
    }

    fn edit_conflicts_with_fallback(&self, source: FrontLineOrderId) -> bool {
        self.fallback_for_source(source).is_some_and(|p| {
            p.phase.holds_responsibility() || p.phase == crate::FallbackPhase::Planned
        })
    }

    pub(in crate::state) fn replace_front_line_geometry(
        &mut self,
        faction: FactionId,
        id: FrontLineOrderId,
        submitted: &[FrontLineEdge],
    ) -> FrontLineCommandResult {
        let edges = match self.validated_front_line_edit(faction, id, submitted) {
            Ok(edges) => edges,
            Err(reason) => return FrontLineCommandResult::Rejected(reason),
        };
        if let Some(line) = self.front_line_order(id)
            && edges == line.reference_edges()
        {
            return FrontLineCommandResult::Replaced {
                order_id: id,
                revision: line.revision(),
            };
        }
        let mut next = self.clone();
        match next.apply_front_line_edit(self, id, edges) {
            Ok(revision) => {
                *self = next;
                FrontLineCommandResult::Replaced {
                    order_id: id,
                    revision,
                }
            }
            Err(reason) => FrontLineCommandResult::Rejected(reason),
        }
    }

    fn apply_front_line_edit(
        &mut self,
        before: &Self,
        source: FrontLineOrderId,
        edges: Vec<FrontLineEdge>,
    ) -> Result<u64, Reject> {
        if let Some(d) = self.command.armies.get_mut(&source) {
            orient_retained_scopes(d, &edges)?;
        }
        let revision = self.install_front_line_geometry(source, edges)?;
        let line = self.front_line_order(source).ok_or(Reject::UnknownOrder)?;
        if self.committed_frontage_topology(source).is_none_or(|t| {
            t.unresolved.is_some()
                || t.components.len() != 1
                || t.primary_component().is_none_or(|p| {
                    p.kind != crate::FrontComponentKind::Open || p.edges != line.reference_edges()
                })
        }) {
            return Err(Reject::UnsafeFrontageChange);
        }
        let mut affected = Vec::new();
        if let Some(old) = before.army_delegation(source) {
            for (&corps, &line) in &old.children {
                let scope = self
                    .army_delegation(source)
                    .and_then(|d| d.scopes.get(&corps))
                    .ok_or(Reject::InsufficientDelegatedScope)?;
                if Some(scope) == old.scopes.get(&corps) {
                    continue;
                }
                if old.overrides.contains_key(&corps)
                    || self.edit_conflicts_with_fallback(line)
                    || self
                        .objective_for_source(line)
                        .is_some_and(|o| o.phase != crate::FrontLineObjectivePhase::Cleared)
                    || self
                        .offensive_plan_for_source(line)
                        .is_some_and(|p| old.child_objectives.get(&corps) != Some(&p.id))
                {
                    return Err(Reject::ActiveFrontlineDuty);
                }
                let faction = self
                    .front_line_order(line)
                    .ok_or(Reject::UnknownOrder)?
                    .owning_faction();
                let reference = crate::frontline::validate_front_line_edges(self, faction, scope)?;
                self.install_front_line_geometry(line, reference)?;
                affected.push(line);
            }
            if self
                .army_frontage_audit(source)
                .is_none_or(|a| a.status != ArmyFrontageStatus::Complete)
            {
                return Err(Reject::UnsafeFrontageChange);
            }
            self.command.army_pending.insert(source);
            self.refresh_operational_summaries();
        } else {
            affected.push(source);
        }
        for &id in &affected {
            let old = before.front_line_order(id).ok_or(Reject::UnknownOrder)?;
            let current = self.front_line_order(id).ok_or(Reject::UnknownOrder)?;
            if current.participation_revision() != old.participation_revision()
                || current.deployment().unit_ids() != old.deployment().unit_ids()
                || current
                    .deployment()
                    .unit_ids()
                    .iter()
                    .any(|unit| self.front_line_assignment_by_unit.get(unit) != Some(&id))
            {
                return Err(Reject::UnsafeFrontageChange);
            }
        }
        let critical = before.army_critical_windows(&affected);
        if self
            .army_critical_windows(&affected)
            .iter()
            .any(|(anchor, missing)| critical.get(anchor).is_none_or(|old| old < missing))
        {
            return Err(Reject::UnsafeFrontageChange);
        }
        Ok(revision)
    }
}

/// An extension around a bend can reverse canonical endpoint order. Follow
/// the shared contact, so the same geographical flank stays with the same
/// Corps. A chain that wraps across both old ends has no single safe seam.
fn orient_retained_scopes(d: &mut ArmyDelegation, edges: &[FrontLineEdge]) -> Result<(), Reject> {
    let previous = d
        .scope_order
        .iter()
        .filter_map(|id| d.retained_scopes.get(id))
        .flatten()
        .enumerate()
        .map(|(index, &edge)| (edge, index))
        .collect::<BTreeMap<_, _>>();
    let mut shared = edges.iter().filter_map(|edge| previous.get(edge));
    let (Some(first), Some(mut last)) = (shared.next(), shared.next()) else {
        return Ok(());
    };
    let reversed = first > last;
    for position in shared {
        if (last > position) != reversed {
            return Err(Reject::UnsafeFrontageChange);
        }
        last = position;
    }
    if reversed {
        d.scope_order.reverse();
        for scope in d.retained_scopes.values_mut() {
            scope.reverse();
        }
    }
    Ok(())
}
