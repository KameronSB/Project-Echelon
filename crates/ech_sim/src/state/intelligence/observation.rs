//! Passive, own-faction observations. Only existing coverage classifications can
//! reflect nearby hostile presence. No enemy accounts, plans or rosters enter here.
use super::*;
use crate::{
    CulminationReason, DefensiveIntent, FallbackPhase, FrontageCoverageCondition,
    OffensiveExecutionPhase, OffensiveLifecycle, OffensiveParticipantStatus, OffensivePlan,
    OffensivePlanId, OffensivePlanStatus, PersonnelCounts, PersonnelPools, ReserveFormationState,
};
use serde::{Deserialize, Serialize};

mod events;
mod signals;
pub(crate) use signals::ObservationIndex;
mod operations;
#[cfg(test)]
mod tests;

/// A command's current, effective responsibility and actual physical force.
/// A missing source, coverage, personnel report or supply report remains unknown.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommanderAssessment {
    pub formation: FormationId,
    pub faction: FactionId,
    pub kind: FormationKind,
    pub superior: Option<FormationId>,
    pub subordinates: Vec<SubordinateAssessment>,
    pub manoeuvre_units: usize,
    pub line_units: usize,
    pub power: u64,
    pub ready_power: u64,
    /// Ready manoeuvre power excluding protected orders, engagements and held reserves.
    pub available_power: u64,
    pub organisation_bp: Option<u16>,
    pub personnel: Option<PersonnelAssessment>,
    pub supply: Option<CommandSupplyAssessment>,
    pub source: Option<FrontLineOrderId>,
    pub source_owner: Option<FormationId>,
    pub generation: Option<u64>,
    pub components: usize,
    pub projection_pending: bool,
    pub geometry_valid: bool,
    pub coverage: Option<CommandCoverage>,
    pub reserve_power: u64,
    pub reserves: Vec<CommandReserve>,
    /// Superior holding this command (or its branch) as an uncommitted reserve.
    pub reserve_owner: Option<FormationId>,
    pub offensive: Option<CommandOffensive>,
    pub defence: Option<DefensiveIntent>,
    pub defence_suspended: bool,
    pub fallback: Option<FallbackPhase>,
    pub manual_orders: usize,
    pub in_combat: usize,
    pub pending_handoff: bool,
}

/// One direct effective subordinate, excluding physical Battalion leaves.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SubordinateAssessment {
    pub formation: FormationId,
    pub power: u64,
    pub ready_power: u64,
    pub critical_gaps: usize,
    pub lifecycle: Option<OffensiveLifecycle>,
}

/// Includes own physical HQs once. The replacement pool is national availability,
/// never a promise of delivery to any particular unit.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PersonnelAssessment {
    pub actual: PersonnelCounts,
    pub authorised: PersonnelCounts,
    pub replacements: Option<PersonnelPools>,
}

/// Demand-weighted stock and actual completed-cycle flow, without a forecast.
/// Access is unknown until a completed cycle was observed while enabled.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommandSupplyAssessment {
    pub stock_bp: u16,
    pub units: usize,
    pub inaccessible: usize,
    pub unknown_access: usize,
    pub demand: u64,
    pub last_consumed: u64,
    pub last_refill: u64,
    pub completed_cycles: u64,
}

/// A physical holder, inbound route and apportioned power are separate measures.
/// Gaps include critical gaps, each counted once.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommandCoverage {
    pub frontage: usize,
    pub occupied: usize,
    pub incoming: usize,
    pub gaps: usize,
    pub critical_gaps: usize,
    pub thin: usize,
    pub required_power: u64,
    pub assigned_power: u64,
    pub present_power: u64,
    pub incoming_power: u64,
}

/// Existing whole-formation designation under this exact owner.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommandReserve {
    pub formation: FormationId,
    pub state: ReserveFormationState,
    pub revision: u64,
    pub participants: usize,
    pub committed: usize,
    pub eligible: bool,
}

/// Stable source-plan identity and observed progress. An Army's participation
/// counts come exclusively from its delegated Corps objectives.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommandOffensive {
    pub id: OffensivePlanId,
    pub revision: u64,
    pub phase: OffensiveExecutionPhase,
    pub lifecycle: OffensiveLifecycle,
    pub culmination: Option<CulminationReason>,
    pub failed_contacts: usize,
    pub failed_participants: usize,
    pub failed_breakthrough: bool,
    pub participants: usize,
    pub satisfied: usize,
    pub objectives: usize,
    pub objectives_held: usize,
    /// This is a delegated or inherited responsibility, without local authority.
    pub delegated: bool,
    pub scoped: bool,
    pub children: Vec<(FormationId, OffensivePlanId, u64)>,
    /// Ownership and lifecycle preconditions only. Admission must still revalidate.
    pub safe: bool,
}

impl GameState {
    /// A private boundary for the scheduler. Inspectors read its retained result.
    pub(super) fn observe_command(
        &self,
        side: FactionId,
        formation: FormationId,
    ) -> Option<CommanderAssessment> {
        let record = self.oob.formation(formation)?;
        if record.faction() != side
            || !record.is_active()
            || record.unit().is_some()
            || (!record.capabilities().can_execute_operations() && !self.is_army(formation))
            || self.command.graph_revision != Some(self.operational_membership_revision)
        {
            return None;
        }
        let summary = self.operational_summary(formation)?;
        let signals = self.intelligence.observations.signals.get(&formation)?;
        let superior = self.command.parents.get(&formation).copied().filter(|id| {
            self.oob
                .formation(*id)
                .is_some_and(|parent| parent.is_active() && parent.faction() == side)
        });
        let source = self
            .front_line_by_formation
            .get(&formation)
            .copied()
            .or_else(|| {
                let parent = superior?;
                let source = *self.front_line_by_formation.get(&parent)?;
                let line = self.front_line_order(source)?;
                line.participating_formations()
                    .contains(&formation)
                    .then_some(source)
            })
            .filter(|id| {
                self.front_line_order(*id)
                    .is_some_and(|line| line.owning_faction() == side)
            });
        let source_owner = source
            .and_then(|id| self.front_line_order(id))
            .map(FrontLineOrder::commanding_formation);
        let topology = source.and_then(|id| self.committed_frontage_topology(id));
        let mut projection_pending = source.is_some_and(|id| {
            topology.is_none()
                || self
                    .pending_front_line_reconciliation
                    .get(&id)
                    .is_some_and(|r| r.projection)
        });
        let mut geometry_valid = !projection_pending
            && topology.is_some_and(|t| {
                t.unresolved.is_none()
                    && (t.components.len() == 1
                        || source.is_some_and(|s| self.army_delegation(s).is_some()))
                    && t.primary_component().is_some_and(|c| {
                        c.kind == crate::FrontComponentKind::Open && !c.edges.is_empty()
                    })
            });
        if let Some(id) = source
            && self.army_delegation(id).is_some()
        {
            let status = self.army_frontage_audit(id).map(|a| a.status);
            projection_pending |= status == Some(crate::ArmyFrontageStatus::ProjectionPending);
            geometry_valid &= status == Some(crate::ArmyFrontageStatus::Complete);
        }
        let children = self
            .command
            .children
            .get(&formation)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let mut reserves = Vec::new();
        let mut subordinates = Vec::new();
        for &child in children {
            let Some(child_record) = self
                .oob
                .formation(child)
                .filter(|f| f.is_active() && f.faction() == side && f.unit().is_none())
            else {
                continue;
            };
            let child_summary = self.operational_summary(child_record.id())?;
            let child_source = self.front_line_by_formation.get(&child).copied();
            subordinates.push(SubordinateAssessment {
                formation: child,
                power: child_summary.power,
                ready_power: child_summary.ready_power,
                critical_gaps: child_summary.critical_gaps,
                lifecycle: child_source
                    .and_then(|id| self.offensive_plan_for_source(id))
                    .filter(|plan| plan.faction == side)
                    .map(|p| p.execution.reorganisation.lifecycle),
            });
            if let Some(reserve) = self.observe_owned_reserve(side, formation, child) {
                reserves.push(reserve);
            }
        }
        self.record_intelligence_reads(1 + subordinates.len() as u64);
        let pending_handoff = self.command_handoff_pending(formation);
        let reserve_owner = self.holding_reserve_owner(formation);
        let defence = source
            .and_then(|id| self.defensive_operation(id))
            .filter(|d| d.faction == side);
        let fallback = source
            .and_then(|id| self.fallback_for_source(id))
            .filter(|p| p.faction == side)
            .map(|p| p.phase);
        let personnel = self
            .formation_personnel_summary(formation)
            .map(|p| PersonnelAssessment {
                actual: p.actual,
                authorised: p.authorised,
                replacements: self
                    .command_formation_country(formation)
                    .and_then(|id| self.country_personnel_pools(id)),
            });
        let coverage = source
            .filter(|_| !projection_pending)
            .and_then(|id| self.command_coverage(id, formation, side, &mut subordinates));
        let mut offensive = source
            .and_then(|id| self.offensive_plan_for_source(id))
            .filter(|plan| plan.faction == side)
            .map(|plan| self.command_offensive(formation, plan));
        if let Some(plan) = &mut offensive {
            plan.safe &= geometry_valid
                && !pending_handoff
                && reserve_owner.is_none()
                && !fallback.is_some_and(FallbackPhase::holds_responsibility)
                && signals.manual_orders == 0
                && signals.in_combat == 0;
        }
        Some(CommanderAssessment {
            formation,
            faction: side,
            kind: record.kind(),
            superior,
            subordinates,
            power: summary.power,
            ready_power: summary.ready_power,
            available_power: signals.available_power,
            line_units: summary.line_units,
            manoeuvre_units: signals.manoeuvre_units,
            organisation_bp: signals.organisation_bp(),
            personnel,
            supply: signals.supply(self.supply.completed_cycles()),
            source,
            source_owner,
            generation: topology.map(|t| t.generation),
            components: topology.map_or(0, |t| t.components.len()),
            projection_pending,
            geometry_valid,
            coverage,
            reserve_power: summary.reserve_power,
            reserves,
            reserve_owner,
            offensive,
            defence: defence.map(|d| d.intent),
            defence_suspended: defence.is_some_and(|d| d.suspended),
            fallback,
            manual_orders: signals.manual_orders,
            in_combat: signals.in_combat,
            pending_handoff,
        })
    }
}
