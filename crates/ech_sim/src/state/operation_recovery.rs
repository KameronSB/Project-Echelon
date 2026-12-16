//! Explicit revision of one local approach. Recovery retains the offensive
//! operation, roster, other contacts and breakthrough authority.
use super::*;
use crate::{
    OffensiveDecisionReason as Decision, OffensiveExecutionPhase as Phase, OffensiveLifecycle,
    OffensiveParticipant, OffensiveParticipantStatus as Status, OffensivePlan, OffensivePlanId,
    OffensivePlanStatus,
};
use serde::{Deserialize, Serialize};

const MAX_BLOCKERS: usize = 32;
const MAX_ATTEMPTS_PER_PLAN: usize = 16;
const MAX_TRACKED_PLANS: usize = 64;
const RECOVERY_WINDOW: u64 = 8;
const CORRIDOR_RADIUS: u32 = 4;
const RECOVERY_HORIZON: TravelTicks = TravelTicks::new(192);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OffensiveRecoveryStatus {
    Planned,
    Advancing,
    Partial,
    Stalled,
    Recovering,
    Paused,
    Complete,
}

impl OffensiveRecoveryStatus {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Planned => "Planned",
            Self::Advancing => "In progress",
            Self::Partial => "Partially executing",
            Self::Stalled => "Stalled",
            Self::Recovering => "Recovering",
            Self::Paused => "Paused",
            Self::Complete => "Complete",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum OffensiveRecoveryBlockerKind {
    FrontageUnavailable,
    FailedContact,
    Capacity,
    FrontageGap,
    NoApproach,
    StrongDefence,
    Readiness,
    Supply,
    Reserve,
    Protected,
    ExploitationLimit,
}

impl OffensiveRecoveryBlockerKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FrontageUnavailable => "Frontage unavailable",
            Self::FailedContact => "Failed contact requires explicit reactivation",
            Self::Capacity => "Approach blocked by stacking capacity",
            Self::FrontageGap => "Frontage needs coverage",
            Self::NoApproach => "No legal approach in the assigned lane",
            Self::StrongDefence => "Estimated defence exceeds local attack power",
            Self::Readiness => "Insufficient organisation",
            Self::Supply => "Low local supply stock",
            Self::Reserve => "Held in reserve",
            Self::Protected => "Protected order or engagement",
            Self::ExploitationLimit => "Exploitation depth exhausted",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct OffensiveRecoveryBlocker {
    pub kind: OffensiveRecoveryBlockerKind,
    pub plan: OffensivePlanId,
    pub coordinate: Option<MicroHexCoord>,
    pub unit: Option<UnitId>,
    pub battle: Option<CombatId>,
}

/// One bounded amendment to an existing child or independent execution.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum OffensiveRecoveryAction {
    Reroute {
        unit: UnitId,
        blocked: MicroHexCoord,
    },
    BypassContact {
        unit: UnitId,
        target: MicroHexCoord,
    },
    RetryContact {
        unit: UnitId,
        target: MicroHexCoord,
    },
}

impl OffensiveRecoveryAction {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Reroute { .. } => "Reconsider blocked approach",
            Self::BypassContact { .. } => "Seek another approach",
            Self::RetryContact { .. } => "Reactivate this contact",
        }
    }

    #[must_use]
    pub const fn unit(self) -> UnitId {
        match self {
            Self::Reroute { unit, .. }
            | Self::BypassContact { unit, .. }
            | Self::RetryContact { unit, .. } => unit,
        }
    }

    #[must_use]
    pub const fn coordinate(self) -> MicroHexCoord {
        match self {
            Self::Reroute { blocked, .. } => blocked,
            Self::BypassContact { target, .. } | Self::RetryContact { target, .. } => target,
        }
    }
}

/// A preview token. Authority and exact affected participant are checked again
/// at admission. The token carries a local Corps plan even for an Army view.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub struct OffensiveRecoveryStamp {
    pub plan: OffensivePlanId,
    pub action: OffensiveRecoveryAction,
    source: FrontLineOrderId,
    generation: u64,
    revision: u64,
    origin: MicroHexCoord,
    occupant: Option<UnitId>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OffensiveRecoveryPreview {
    pub plan: OffensivePlanId,
    pub blockers: Vec<OffensiveRecoveryBlocker>,
    pub recommended: Option<OffensiveRecoveryStamp>,
    pub alternatives: Vec<OffensiveRecoveryStamp>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveRecoveryRejection {
    UnknownPlan,
    WrongFaction,
    Stale,
    Unavailable,
    UnsafeCoverage,
    NoAlternative,
    UnfavourableContact,
}

impl fmt::Display for OffensiveRecoveryRejection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownPlan => "Offensive plan unavailable",
            Self::WrongFaction => "Offensive plan belongs to another faction",
            Self::Stale => "Situation changed. Review the approach again",
            Self::Unavailable => "Current command duties prevent recovery",
            Self::UnsafeCoverage => "This unit is needed to hold the frontage",
            Self::NoAlternative => "No alternate approach in the assigned lane",
            Self::UnfavourableContact => "Current contact still lacks a supported attack",
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum OffensiveRecoveryResult {
    Applied(OffensivePlanId),
    Rejected(OffensiveRecoveryRejection),
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct RecoveryAttempt {
    stamp: OffensiveRecoveryStamp,
    tick: u64,
    shoulder: BTreeSet<MicroHexCoord>,
    objective: Option<MicroHexCoord>,
}

/// Bounded authoritative evidence and temporary friendly transit corridors.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct OffensiveRecoveryState {
    attempts: BTreeMap<OffensivePlanId, Vec<RecoveryAttempt>>,
    avoid: BTreeMap<(OffensivePlanId, UnitId), RecoveryAttempt>,
}

impl OffensiveRecoveryState {
    pub(crate) fn present(&self) -> bool {
        !self.attempts.is_empty()
    }

    pub(crate) fn validate_saved_storage(&self) -> Result<(), String> {
        if self.attempts.len() > MAX_TRACKED_PLANS
            || self.attempts.iter().any(|(plan, entries)| {
                entries.is_empty()
                    || entries.len() > MAX_ATTEMPTS_PER_PLAN
                    || entries.iter().any(|a| {
                        a.stamp.plan != *plan
                            || a.shoulder.len() > 60
                            || a.shoulder.iter().any(|cell| {
                                cell.distance_to(a.stamp.origin) > u64::from(CORRIDOR_RADIUS)
                            })
                    })
                    || entries.windows(2).any(|p| p[0].tick > p[1].tick)
            })
            || self.avoid.iter().any(|(&(plan, unit), attempt)| {
                attempt.stamp.plan != plan
                    || attempt.stamp.action.unit() != unit
                    || matches!(
                        attempt.stamp.action,
                        OffensiveRecoveryAction::RetryContact { .. }
                    )
                    || self
                        .attempts
                        .get(&plan)
                        .is_none_or(|entries| !entries.contains(attempt))
            })
        {
            return Err("Invalid offensive recovery history".into());
        }
        Ok(())
    }

    fn record(&mut self, attempt: RecoveryAttempt) {
        let stamp = attempt.stamp;
        if !self.attempts.contains_key(&stamp.plan)
            && self.attempts.len() >= MAX_TRACKED_PLANS
            && let Some(retired) = self.prunable_plan()
        {
            self.attempts.remove(&retired);
        }
        let entries = self.attempts.entry(stamp.plan).or_default();
        if entries.len() >= MAX_ATTEMPTS_PER_PLAN {
            let retired = entries.remove(0);
            let key = (stamp.plan, retired.stamp.action.unit());
            if self.avoid.get(&key) == Some(&retired) {
                self.avoid.remove(&key);
            }
        }
        if !matches!(stamp.action, OffensiveRecoveryAction::RetryContact { .. }) {
            self.avoid
                .insert((stamp.plan, stamp.action.unit()), attempt.clone());
        }
        entries.push(attempt);
    }

    pub(super) fn end_execution(&mut self, id: OffensivePlanId) {
        self.avoid.retain(|(plan, _), _| *plan != id);
    }

    fn prunable_plan(&self) -> Option<OffensivePlanId> {
        self.attempts
            .iter()
            .filter_map(|(&id, attempts)| {
                let no_avoidance = !self.avoid.keys().any(|(plan, _)| *plan == id);
                no_avoidance.then(|| (attempts.last().map_or(0, |a| a.tick), id))
            })
            .min()
            .map(|(_, id)| id)
    }

    pub(super) fn end_avoidance(&mut self, plan: OffensivePlanId, unit: UnitId) {
        self.avoid.remove(&(plan, unit));
    }
}

impl GameState {
    /// Passive operation status based on actual orders, not nominal readiness.
    #[must_use]
    pub fn offensive_recovery_status(
        &self,
        id: OffensivePlanId,
    ) -> Option<OffensiveRecoveryStatus> {
        use OffensiveRecoveryStatus as S;
        let plan = self.offensive_plan(id)?;
        let result = match plan.execution.phase {
            Phase::Planned => S::Planned,
            Phase::Paused => S::Paused,
            Phase::Completed => S::Complete,
            Phase::Active => {
                let facts = self.operational_facts(id)?;
                if facts.moving > 0 || facts.engaged > 0 || facts.pending > 0 {
                    if facts.active_lanes < facts.lanes.len()
                        || facts.capacity_blocks > 0
                        || facts.failed_contacts > 0
                    {
                        S::Partial
                    } else {
                        S::Advancing
                    }
                } else if facts.recovering > 0
                    && facts.lanes.iter().any(|lane| {
                        matches!(
                            lane.lifecycle,
                            OffensiveLifecycle::Culminated | OffensiveLifecycle::Reorganising
                        )
                    })
                    || self.offensive_recovery_recent(id)
                {
                    S::Recovering
                } else {
                    S::Stalled
                }
            }
        };
        Some(result)
    }

    /// Whether this operation or one of its currently linked lanes recently
    /// admitted a recovery amendment. No route or participant scan is needed.
    #[must_use]
    pub fn offensive_recovery_recent(&self, id: OffensivePlanId) -> bool {
        if !self.offensive_recovery.present() {
            return false;
        }
        let Some(plan) = self.offensive_plan(id) else {
            return false;
        };
        self.execution_plans(plan).iter().any(|lane| {
            lane.execution.phase == Phase::Active
                && self
                    .offensive_recovery
                    .attempts
                    .get(&lane.id)
                    .and_then(|entries| entries.last())
                    .is_some_and(|a| {
                        self.clock.elapsed().value().saturating_sub(a.tick) < RECOVERY_WINDOW
                    })
        })
    }

    /// Retained blockers and a suggested local amendment. No route search,
    /// strength estimation, authority change or retry scheduling occurs here.
    #[must_use]
    pub fn offensive_recovery_preview(
        &self,
        id: OffensivePlanId,
    ) -> Option<OffensiveRecoveryPreview> {
        let plan = self.offensive_plan(id)?;
        let mut blockers = BTreeSet::new();
        let mut alternatives = Vec::new();
        for lane in self.execution_plans(plan) {
            self.observe_recovery_lane(lane, &mut blockers, &mut alternatives);
        }
        let recommended = alternatives.first().copied();
        Some(OffensiveRecoveryPreview {
            plan: id,
            blockers: blockers.into_iter().take(MAX_BLOCKERS).collect(),
            recommended,
            alternatives,
        })
    }

    fn observe_recovery_lane(
        &self,
        plan: &OffensivePlan,
        blockers: &mut BTreeSet<OffensiveRecoveryBlocker>,
        alternatives: &mut Vec<OffensiveRecoveryStamp>,
    ) {
        use OffensiveRecoveryBlockerKind as K;
        if plan.execution.phase != Phase::Active {
            return;
        }
        let mut push = |kind, coordinate, unit, battle| {
            blockers.insert(OffensiveRecoveryBlocker {
                kind,
                plan: plan.id,
                coordinate,
                unit,
                battle,
            });
        };
        let topology = self.committed_frontage_topology(plan.source);
        if topology.is_none() || plan.execution.suspended.is_some() {
            push(K::FrontageUnavailable, None, None, None);
        }
        if let Some(windows) = plan
            .execution
            .last_inputs
            .as_ref()
            .and_then(|i| i.coverage.as_ref())
        {
            for window in &windows.windows {
                if matches!(
                    window.condition,
                    crate::FrontageCoverageCondition::CriticalGap
                        | crate::FrontageCoverageCondition::Gap
                ) {
                    push(K::FrontageGap, Some(window.anchor), None, None);
                }
            }
        }
        for &target in &plan.execution.failed_contacts {
            push(
                K::FailedContact,
                Some(target),
                None,
                self.active_combat_at(target),
            );
        }
        for p in &plan.execution.participants {
            if matches!(p.status, Status::Removed | Status::Satisfied) {
                continue;
            }
            let Some(unit) = self.unit(p.unit_id) else {
                continue;
            };
            let battle = self.engagement_for_unit(p.unit_id);
            let target = p.decision.target.or(Some(unit.position()));
            let blocker = match p.decision.reason {
                Decision::FailedContact => Some(K::FailedContact),
                Decision::NoLegalApproach
                | Decision::NoLegalTarget
                | Decision::OutsideLocalResponsibility
                | Decision::ExposedAdvance => Some(K::NoApproach),
                Decision::InsufficientEstimatedStrength => Some(K::StrongDefence),
                Decision::InsufficientOrganisation => Some(K::Readiness),
                Decision::ManualOverride | Decision::AlreadyEngaged => Some(K::Protected),
                Decision::OperationalReserve => Some(K::Reserve),
                Decision::FrontageSafety | Decision::FrontageHold => Some(K::FrontageGap),
                _ => None,
            };
            if let Some(kind) = blocker {
                push(kind, target, Some(p.unit_id), battle);
            }
            if self.recovery_low_stock(unit) {
                push(K::Supply, Some(unit.position()), Some(p.unit_id), battle);
            }
            if plan
                .execution
                .breakthroughs
                .commitments
                .get(&p.unit_id)
                .is_some_and(|c| {
                    c.halt_reason == Some(crate::OffensiveExploitationHaltReason::DepthLimit)
                })
            {
                push(K::ExploitationLimit, target, Some(p.unit_id), battle);
            }
            if let Some((blocked, _)) = self.offensive_capacity_block(plan.id, p.unit_id) {
                push(K::Capacity, Some(blocked), Some(p.unit_id), battle);
            }
            if alternatives.len() < MAX_BLOCKERS
                && let Some(stamp) = self.recovery_stamp(plan, p)
            {
                alternatives.push(stamp);
            }
        }
    }

    fn recovery_low_stock(&self, unit: &Unit) -> bool {
        self.supply_config().is_some_and(|config| {
            self.supply.stocks.get(&unit.id()).is_some_and(|stock| {
                u64::from(stock.stock) * 100 < u64::from(config.capacity(unit.role())) * 30
            })
        })
    }

    fn offensive_capacity_block(
        &self,
        plan: OffensivePlanId,
        unit: UnitId,
    ) -> Option<(MicroHexCoord, UnitId)> {
        let order = self.order(unit)?;
        if order.status() == OrderStatus::Blocked
            && order.source() == (MovementPlanSource::OffensivePlan { plan_id: plan })
            && let Some(MovementBlockReason::OccupiedEdge {
                coordinate,
                occupant,
            }) = order.block_reason()
            && self.unit(occupant)?.faction() == self.unit(unit)?.faction()
            && self.blocking_occupant_for(unit, coordinate) == Some(occupant)
        {
            Some((coordinate, occupant))
        } else {
            None
        }
    }

    fn recovery_stamp(
        &self,
        plan: &OffensivePlan,
        participant: &OffensiveParticipant,
    ) -> Option<OffensiveRecoveryStamp> {
        use OffensiveRecoveryAction as A;
        let unit = participant.unit_id;
        let record = self.unit(unit)?;
        let topology = self.committed_frontage_topology(plan.source)?;
        if let Some(parent) = self.delegating_army_source(plan.source) {
            self.committed_frontage_topology(parent)?;
        }
        if plan.execution.phase != Phase::Active
            || plan.execution.suspended.is_some()
            || self.offensive.controllers.get(&unit) != Some(&plan.id)
            || self.branch_handoff_pending(plan.owner)
            || participant.status == Status::Removed
            || !self.offensive_ready(unit, plan.execution.posture)
            || self.recovery_low_stock(record)
            || self.defensive_manual(unit)
            || self.has_offensive_manual_override(plan.id, unit)
            || self.engagement_for_unit(unit).is_some()
            || self.coherent_reserve_holds(unit)
            || self.mission_owns_unit(unit)
            || self.recovery_corridor(plan.id, unit).is_some()
            || self.fallback_holds_unit(plan.source, unit)
            || plan.execution.reserves.selected.contains(&unit)
            || plan.execution.safety.holds.contains_key(&unit)
            || plan.execution.breakthroughs.commitments.contains_key(&unit)
            || plan.execution.local_tasks.rejoin_cells.contains_key(&unit)
            || plan
                .execution
                .local_tasks
                .active
                .values()
                .any(|task| task.participants.contains(&unit))
            || !participant.lane.contains(&record.position())
        {
            return None;
        }
        let (action, occupant) = if let Some((blocked, occupant)) =
            self.offensive_capacity_block(plan.id, unit)
        {
            (A::Reroute { unit, blocked }, Some(occupant))
        } else if participant.status == Status::Failed
            && let Some(target) = participant.decision.target
            && plan.execution.failed_contacts.contains(&target)
        {
            let any_other_failed = plan.execution.participants.iter().any(|p| {
                p.unit_id != unit && p.status == Status::Failed && p.decision.target == Some(target)
            });
            if participant.objectives.contains(&target) && !any_other_failed {
                (A::RetryContact { unit, target }, None)
            } else {
                (A::BypassContact { unit, target }, None)
            }
        } else {
            return None;
        };
        let stamp = OffensiveRecoveryStamp {
            plan: plan.id,
            action,
            source: plan.source,
            generation: topology.generation,
            revision: plan.revision,
            origin: record.position(),
            occupant,
        };
        if !matches!(action, A::RetryContact { .. })
            && !record
                .position()
                .checked_neighbours()
                .into_iter()
                .flatten()
                .any(|cell| {
                    cell != action.coordinate()
                        && (participant.lane.contains(&cell)
                            || self.coverage_friendly_cell(plan.faction, cell))
                        && self.map.get(cell).is_some_and(|tile| tile.is_traversable())
                        && self.blocking_occupant_for(unit, cell).is_none()
                })
        {
            return None;
        }
        let already = self
            .offensive_recovery
            .attempts
            .get(&plan.id)
            .is_some_and(|attempts| {
                attempts
                    .iter()
                    .rev()
                    .take_while(|a| {
                        self.clock.elapsed().value().saturating_sub(a.tick) < RECOVERY_WINDOW
                    })
                    .any(|a| {
                        a.stamp.action == action
                            && a.stamp.origin == stamp.origin
                            && a.stamp.occupant == occupant
                    })
            });
        (!already).then_some(stamp)
    }

    pub(super) fn recover_offensive_plan(
        &mut self,
        faction: FactionId,
        stamp: OffensiveRecoveryStamp,
    ) -> OffensiveRecoveryResult {
        match self.apply_offensive_recovery(faction, stamp) {
            Ok(()) => OffensiveRecoveryResult::Applied(stamp.plan),
            Err(reason) => OffensiveRecoveryResult::Rejected(reason),
        }
    }

    fn apply_offensive_recovery(
        &mut self,
        faction: FactionId,
        stamp: OffensiveRecoveryStamp,
    ) -> Result<(), OffensiveRecoveryRejection> {
        use OffensiveRecoveryAction as A;
        use OffensiveRecoveryRejection as R;
        let plan = self.offensive_plan(stamp.plan).ok_or(R::UnknownPlan)?;
        if plan.faction != faction {
            return Err(R::WrongFaction);
        }
        let unit = stamp.action.unit();
        let has_member = self
            .command
            .unit_formations
            .get(&unit)
            .is_some_and(|&leaf| {
                self.oob
                    .is_effective_ancestor_of(plan.owner, leaf, self.clock.elapsed())
            });
        if !has_member
            || (self.countries.explicit
                && self.unit_country(unit) != self.command_formation_country(plan.owner))
        {
            return Err(R::Unavailable);
        }
        let participant = plan
            .execution
            .participants
            .iter()
            .find(|p| p.unit_id == unit)
            .ok_or(R::Unavailable)?;
        if self.recovery_stamp(plan, participant) != Some(stamp) {
            return Err(R::Stale);
        }
        if self.offensive_plan_status(plan.id) != Some(OffensivePlanStatus::Ready) {
            return Err(R::Unavailable);
        }
        if !self.offensive_recovery.attempts.contains_key(&plan.id)
            && self.offensive_recovery.attempts.len() >= MAX_TRACKED_PLANS
            && self.offensive_recovery.prunable_plan().is_none()
        {
            return Err(R::Unavailable);
        }
        if !self.coverage_removal_safe(
            plan.source,
            self.defensive.records.get(&plan.source),
            &BTreeSet::from([unit]),
        ) {
            return Err(R::UnsafeCoverage);
        }
        let target = stamp.action.coordinate();
        let excluded = self.secondary_frontage_contact_cells(plan.source);
        let (shoulder, objective) = match stamp.action {
            A::RetryContact { .. } => {
                if excluded.contains(&target)
                    || !participant.lane.contains(&target)
                    || stamp.origin.distance_to(target) != 1
                    || self.offensive_exposure(faction, participant, target)
                        > plan.execution.posture.rules().maximum_exposure
                {
                    return Err(R::UnfavourableContact);
                }
                let enemy = self.estimate_enemy_strength(faction, target);
                if enemy.known_defenders > 0 {
                    let friendly = self.estimate_friendly_attack(&[unit], target);
                    if friendly.active_attackers == 0
                        || u64::from(friendly.attack_power) * 100
                            < u64::from(enemy.defence_power)
                                * u64::from(plan.execution.posture.rules().required_ratio_percent)
                    {
                        return Err(R::UnfavourableContact);
                    }
                }
                (BTreeSet::new(), None)
            }
            A::Reroute { .. } | A::BypassContact { .. } => {
                let destination = participant
                    .objectives
                    .iter()
                    .copied()
                    .find(|&cell| {
                        self.control_at(cell) != Some(TerritorialControl::Controlled(faction))
                    })
                    .ok_or(R::NoAlternative)?;
                let shoulder = super::defensive::local_cells(stamp.origin, CORRIDOR_RADIUS)
                    .into_iter()
                    .filter(|cell| {
                        !participant.lane.contains(cell)
                            && !excluded.contains(cell)
                            && self.coverage_friendly_cell(faction, *cell)
                            && cell
                                .checked_neighbours()
                                .into_iter()
                                .flatten()
                                .any(|adjacent| participant.lane.contains(&adjacent))
                    })
                    .collect::<BTreeSet<_>>();
                let permitted = participant
                    .lane
                    .iter()
                    .copied()
                    .chain(shoulder.iter().copied())
                    .filter(|cell| {
                        *cell != target
                            && !excluded.contains(cell)
                            && !plan.execution.failed_contacts.contains(cell)
                    })
                    .collect::<BTreeSet<_>>();
                let allowed = crate::movement::plan_advance_route_in_cells(
                    self,
                    unit,
                    stamp.origin,
                    destination,
                    RECOVERY_HORIZON,
                    Some(&permitted),
                );
                if !matches!(allowed, Ok(AdvanceRoutePlan::Found(route)) if route.peaceful_route().path().len() > 1 || route.immediate_contact().is_some())
                {
                    return Err(R::NoAlternative);
                }
                (shoulder, Some(destination))
            }
        };

        let mut execution = plan.execution.clone();
        if matches!(stamp.action, A::RetryContact { .. }) {
            execution.failed_contacts.remove(&target);
        }
        if let Some(p) = execution
            .participants
            .iter_mut()
            .find(|p| p.unit_id == unit)
        {
            p.status = Status::Waiting;
            p.decision = Default::default();
        }
        if matches!(stamp.action, A::Reroute { .. }) {
            self.cancel_destination_intent_only(
                unit,
                DestinationIntentCancellationReason::ExplicitStop,
            );
            self.clear_order_for_engagement(unit);
        }
        execution.last_inputs = None;
        self.offensive_recovery.record(RecoveryAttempt {
            stamp,
            tick: self.clock.elapsed().value(),
            shoulder,
            objective,
        });
        self.store_offensive_execution(stamp.plan, execution);
        self.offensive.pending.insert(unit);
        Ok(())
    }

    /// Retained friendly transit while a unit goes around one exact obstacle.
    /// Callers must recheck current friendliness and exclusions.
    pub(super) fn recovery_corridor(
        &self,
        plan: OffensivePlanId,
        unit: UnitId,
    ) -> Option<(MicroHexCoord, &BTreeSet<MicroHexCoord>)> {
        let attempt = self.offensive_recovery.avoid.get(&(plan, unit))?;
        Some((attempt.stamp.action.coordinate(), &attempt.shoulder))
    }

    /// Recheck the temporary friendly-only edge just before physical entry.
    pub(super) fn offensive_recovery_entry_invalid(
        &self,
        unit: UnitId,
        target: MicroHexCoord,
    ) -> bool {
        let Some(plan) = self.offensive.controllers.get(&unit).copied() else {
            return false;
        };
        if !self
            .recovery_corridor(plan, unit)
            .is_some_and(|(_, shoulder)| shoulder.contains(&target))
        {
            return false;
        }
        if self.order(unit).is_none_or(|order| {
            order.source() != (MovementPlanSource::OffensivePlan { plan_id: plan })
        }) {
            return false;
        }
        self.offensive_plan(plan).is_none_or(|record| {
            !self.coverage_friendly_cell(record.faction, target)
                || self
                    .delegating_army_source(record.source)
                    .is_some_and(|parent| self.committed_frontage_topology(parent).is_none())
                || self
                    .secondary_frontage_contact_cells(record.source)
                    .contains(&target)
        })
    }

    pub(super) fn complete_recovery_transit(&mut self, plan: OffensivePlanId, unit: UnitId) {
        if self
            .offensive_recovery
            .avoid
            .get(&(plan, unit))
            .is_some_and(|attempt| {
                let Some(objective) = attempt.objective else {
                    return true;
                };
                self.unit(unit).is_none_or(|record| {
                    let at = record.position();
                    at.distance_to(attempt.stamp.origin) > u64::from(CORRIDOR_RADIUS)
                        || (at.distance_to(objective)
                            < attempt.stamp.action.coordinate().distance_to(objective)
                            && self.offensive_plan(plan).is_some_and(|p| {
                                p.execution
                                    .participants
                                    .iter()
                                    .any(|p| p.unit_id == unit && p.lane.contains(&at))
                            }))
                })
            })
        {
            self.offensive_recovery.end_avoidance(plan, unit);
        }
    }
}
