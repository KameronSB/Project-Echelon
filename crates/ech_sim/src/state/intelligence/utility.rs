//! Integer policy V1. Candidate order is stable even if construction order changes.
use super::*;
use CommanderAction as A;
use IntelligenceReason as R;
use OffensiveExecutionPhase as Phase;

pub(super) const VERSION: u16 = 1;
pub(super) const COMMITMENT: u64 = 48;
pub(super) const BACKOFF: u64 = 64;
pub(super) const MIN_REVIEW: u64 = 4;
pub(super) const REQUEST_LIFE: u64 = 192;
pub(super) const EVALUATIONS: usize = 16;
pub(super) const SUBMISSIONS: usize = 2;
pub(super) const EXPIRATIONS: usize = 16;
pub(super) const LOW_ORG: u16 = 5000;
pub(super) const RECOVERED_ORG: u16 = 7500;
pub(super) const LOW_STOCK: u16 = 3000;
pub(super) const RECOVERED_STOCK: u16 = 6500;
const RETENTION: i32 = 6;

pub(super) fn interval(kind: FormationKind, count: usize, id: FormationId) -> u64 {
    let base = match kind {
        FormationKind::Army => 16,
        FormationKind::ArmyCorps => 24,
        _ => 48,
    };
    base.max((count as u64).div_ceil(12)) + u64::from(id.value() % 7)
}

impl CommanderAssessment {
    /// A genuine shortage is needed even for an advisory request.
    pub(super) fn shortage(&self) -> Option<R> {
        if self.supply.is_some_and(|s| {
            s.stock_bp < LOW_STOCK || (s.units > 0 && s.inaccessible * 2 >= s.units)
        }) {
            Some(R::Supply)
        } else if self.manoeuvre_units > 0
            && (self.organisation_bp.is_some_and(|bp| bp < LOW_ORG)
                || self.ready_power.saturating_mul(2) < self.power)
        {
            Some(R::Readiness)
        } else if self
            .personnel
            .is_some_and(|p| p.actual.total() * 4 < p.authorised.total() * 3)
        {
            Some(R::Understrength)
        } else if self.coverage.is_some_and(|c| c.critical_gaps > 0) {
            Some(R::Gaps)
        } else if self.coverage.is_some_and(|c| {
            c.frontage > 0
                && (c.required_power > c.assigned_power
                    || c.frontage > self.manoeuvre_units
                    || (c.gaps > c.incoming
                        && c.present_power.saturating_add(c.incoming_power) < c.required_power)
                    || (c.thin > 0 && self.available_power < c.required_power))
        }) {
            Some(R::Thin)
        } else {
            None
        }
    }

    pub(super) fn recovered(&self) -> bool {
        self.shortage().is_none()
            && self.ready_power > 0
            && self.ready_power.saturating_mul(4) >= self.power.saturating_mul(3)
            && self.organisation_bp.is_some_and(|v| v >= RECOVERED_ORG)
            && self.supply.is_none_or(|s| {
                s.stock_bp >= RECOVERED_STOCK && s.inaccessible == 0 && s.unknown_access == 0
            })
            && self
                .coverage
                .is_some_and(|c| c.frontage > 0 && c.gaps == 0 && c.thin == 0)
    }

    pub(super) fn protected(&self) -> Option<R> {
        if self.pending_handoff {
            Some(R::Handoff)
        } else if self.source.is_some()
            && (self.projection_pending || !self.geometry_valid || self.components != 1)
        {
            Some(R::Topology)
        } else if self.reserve_owner.is_some() {
            Some(R::Borrowed)
        } else if self.manual_orders != 0 {
            Some(R::Protected)
        } else if self.in_combat != 0 {
            Some(R::Combat)
        } else if self
            .fallback
            .is_some_and(crate::FallbackPhase::holds_responsibility)
        {
            Some(R::Fallback)
        } else {
            None
        }
    }
}

impl Controller {
    fn permits(&self, action: A) -> bool {
        let p = self.policy.permissions;
        if action == A::ConsiderFallback {
            return false;
        }
        self.policy.mode == CommanderMode::Assisted
            || match action {
                A::Suspend => p.manage_operations && p.suspend,
                A::Resume => p.manage_operations && p.resume,
                A::Recover(_) => p.manage_operations && p.resume,
                A::CommitReserve(_) => p.commit_reserves,
                A::Request(_) => p.request_support,
                _ => true,
            }
    }
}

impl CommanderCandidate {
    fn admitted(&self) -> bool {
        self.blocker.is_none() && (self.permitted || self.action == A::ConsiderFallback)
    }
    pub(super) fn rank(&self) -> (bool, i32, Reverse<A>) {
        (self.admitted(), self.score, Reverse(self.action))
    }
}

fn operation_barrier(a: &CommanderAssessment, p: &CommandOffensive) -> Option<R> {
    if p.failed_contacts > 0 || p.failed_participants > 0 || p.failed_breakthrough {
        Some(R::FailedContact)
    } else if p.delegated || p.scoped || a.source_owner != Some(a.formation) {
        Some(R::Borrowed)
    } else if p.lifecycle != OffensiveLifecycle::Executing {
        Some(R::Recovery)
    } else if !p.safe {
        Some(R::Blocked)
    } else {
        None
    }
}

impl GameState {
    pub(super) fn evaluate_commander(&self, id: FormationId) -> Option<IntelligenceDecision> {
        let c = self.intelligence.controllers.get(&id)?;
        let a = self.observe_command(c.faction, id)?;
        let now = self.clock.elapsed().value();
        let incoming = self.intelligence.requests.first(id);
        let previous = c.decision.as_ref();
        let mut candidates = Vec::with_capacity(6);
        let mut offer = |action: A, reason: R, score: i32, blocker: Option<R>| {
            let request = incoming.filter(|_| reason == R::Subordinate).map(|r| r.id);
            let blocker = blocker.or_else(|| {
                c.rejected
                    .is_some_and(|old| old == RejectedProposal::new(&a, action, request))
                    .then_some(R::Refused)
            });
            let retained = previous.is_some_and(|d| {
                d.action == action
                    && matches!(
                        d.outcome,
                        DecisionOutcome::Recommended | DecisionOutcome::Retained
                    )
            });
            candidates.push(CommanderCandidate {
                action,
                reason,
                score: score + if retained { RETENTION } else { 0 },
                permitted: c.permits(action),
                blocker,
            });
        };
        // Only an explicit local choice opts a controller into the new gate.
        // Approval reaches this same fresh assessment. UI cache age is irrelevant.
        let doctrine = self
            .force_policy
            .local
            .get(&id)
            .filter(|_| a.offensive.is_some())
            .map(|&posture| {
                self.assess_strength(id)
                    .map(|r| crate::assess_doctrine(&r, posture))
            });
        let preserve = doctrine
            .as_ref()
            .is_some_and(|v| v.as_ref().is_none_or(|d| !d.sustain));
        let launch_blocked = doctrine
            .as_ref()
            .is_some_and(|v| v.as_ref().is_none_or(|d| !d.admit));
        let shortage = a.shortage();
        let protected = a.protected();
        let barrier = protected.or((now < c.commitment || now < c.retry).then_some(R::Cooldown));
        let recovery = a
            .offensive
            .as_ref()
            .is_some_and(|p| p.lifecycle != OffensiveLifecycle::Executing);
        if recovery {
            offer(A::Reorganise, R::Recovery, 70, None);
        } else if let Some(reason) = protected {
            offer(A::Wait, reason, 40, None);
        } else if a.defence.is_some() && !a.defence_suspended {
            offer(A::Defend, R::Defensive, 30, None);
        } else if a.source.is_some() || a.offensive.is_some() {
            offer(A::Continue, R::Stable, 25, None);
        } else {
            offer(A::Wait, R::NoDuty, 20, None);
        }
        if let Some(p) = &a.offensive {
            let stop = barrier.or_else(|| operation_barrier(&a, p));
            if p.phase == Phase::Active
                && !p.scoped
                && a.source_owner == Some(id)
                && self
                    .offensive_plan(p.id)
                    .is_some_and(|plan| plan.owner == id)
                && let Some(stamp) = self
                    .offensive_recovery_preview(p.id)
                    .and_then(|p| p.recommended)
                && stamp.plan == p.id
            {
                let recovery_barrier = if now < c.commitment || now < c.retry {
                    Some(R::Cooldown)
                } else {
                    protected.filter(|r| !matches!(r, R::Protected | R::Combat))
                };
                offer(
                    A::Recover(stamp),
                    R::Approach,
                    92,
                    recovery_barrier.or(preserve.then_some(R::ForceBalance)),
                );
            }
            if p.phase == Phase::Active
                && let Some(reason) = shortage.or(preserve.then_some(R::ForceBalance))
            {
                offer(
                    A::Suspend,
                    reason,
                    if reason == R::Thin { 90 } else { 110 },
                    stop,
                );
            }
            if p.phase == Phase::Paused {
                let owned = c.pause.as_ref().is_some_and(|stamp| {
                    stamp.id == p.id
                        && stamp.revision == p.revision
                        && stamp.source == a.source
                        && stamp.membership == self.operational_membership_revision
                        && stamp.children == p.children
                });
                offer(
                    A::Resume,
                    R::Recovered,
                    85,
                    (!owned)
                        .then_some(R::PlayerPaused)
                        .or(stop)
                        .or(launch_blocked.then_some(R::ForceBalance))
                        .or_else(|| (!a.recovered()).then_some(shortage.unwrap_or(R::Readiness))),
                );
            }
        }
        if let Some(reason) = incoming.map(|_| R::Subordinate).or(shortage) {
            let response = c.response.filter(|r| incoming.is_none() && r.applies(&a));
            let reserve = a
                .reserves
                .iter()
                .filter(|r| r.eligible)
                .min_by_key(|r| r.formation);
            let review_only =
                reason == R::Supply || incoming.is_some_and(|r| r.kind == RequestKind::Review);
            if !review_only && let Some(r) = reserve.or_else(|| a.reserves.first()) {
                offer(
                    A::CommitReserve(r.formation),
                    reason,
                    if incoming.is_some() { 105 } else { 88 },
                    barrier
                        .or_else(|| {
                            response
                                .is_some_and(|s| s.mobilised)
                                .then_some(R::Addressed)
                        })
                        .or_else(|| (!r.eligible).then_some(R::NoReserve)),
                );
            }
            let kind = if review_only {
                RequestKind::Review
            } else if incoming.is_some() {
                RequestKind::Support
            } else if matches!(reason, R::Thin | R::Gaps) {
                RequestKind::Reserve
            } else {
                RequestKind::Support
            };
            let blocker = if a.pending_handoff {
                Some(R::Handoff)
            } else if protected == Some(R::Topology) {
                Some(R::Topology)
            } else if !self.can_report(id, a.superior) {
                Some(R::NoSuperior)
            } else if self.intelligence.requests.outgoing.contains_key(&id) {
                Some(R::Reported)
            } else if response.is_some_and(|s| s.reported) {
                Some(R::Addressed)
            } else if now < c.retry || now < c.commitment {
                Some(R::Cooldown)
            } else {
                None
            };
            offer(
                A::Request(kind),
                reason,
                if incoming.is_some() { 78 } else { 75 },
                blocker,
            );
            if a.defence.is_some() && matches!(shortage, Some(R::Readiness | R::Supply | R::Gaps)) {
                offer(A::ConsiderFallback, shortage.unwrap_or(reason), 55, barrier);
            }
        }
        candidates.sort_by_key(|item| Reverse(item.rank()));
        let best = *candidates.first()?;
        let mut outcome = match best.action {
            A::Wait | A::Continue | A::Defend | A::Reorganise => DecisionOutcome::Retained,
            _ => DecisionOutcome::Recommended,
        };
        let mut reason = best.reason;
        if outcome == DecisionOutcome::Retained
            && !recovery
            && let Some(blocked) = candidates
                .iter()
                .filter(|x| !x.admitted())
                .max_by_key(|x| x.rank())
        {
            reason = blocked.blocker.unwrap_or(R::Permission);
            outcome = DecisionOutcome::Blocked;
        }
        let request = incoming
            .filter(|_| {
                best.reason == R::Subordinate
                    && matches!(best.action, A::Request(_) | A::CommitReserve(_))
            })
            .map(|r| r.id);
        Some(IntelligenceDecision {
            id: 0,
            tick: now,
            action: best.action,
            reason,
            outcome,
            assessment: a,
            candidates,
            request,
            membership: self.operational_membership_revision,
        })
    }
}
