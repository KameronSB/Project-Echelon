//! A single absolute due key per controller. Unserved keys retain their age,
//! even when an event or another submission wakes the same commander again.
use super::*;
use std::sync::atomic::{AtomicU64, Ordering};
use utility::{EVALUATIONS, MIN_REVIEW, SUBMISSIONS};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct IntelligenceDiagnostics {
    pub evaluations: u64,
    pub candidates: u64,
    pub summary_reads: u64,
    pub affected: u64,
    pub submissions: u64,
    pub rejected: u64,
    pub backlog: usize,
    pub due: usize,
    pub controllers: usize,
    pub requests: usize,
    pub peak_backlog: usize,
}

#[derive(Debug, Default)]
pub(crate) struct Counters {
    totals: IntelligenceDiagnostics,
    reads: AtomicU64,
    // Passive timing buckets are never consulted by the scheduler.
    future: BTreeMap<u64, usize>,
}
impl Clone for Counters {
    fn clone(&self) -> Self {
        Self {
            totals: self.totals,
            reads: AtomicU64::new(self.reads.load(Ordering::Relaxed)),
            future: self.future.clone(),
        }
    }
}
impl Counters {
    fn schedule(&mut self, tick: u64, now: u64) {
        if tick <= now {
            self.totals.backlog += 1;
        } else {
            *self.future.entry(tick).or_default() += 1;
        }
    }
    fn remove(&mut self, tick: u64, now: u64) {
        if tick <= now {
            self.totals.backlog = self.totals.backlog.saturating_sub(1);
        } else if let Some(n) = self.future.get_mut(&tick) {
            *n = n.saturating_sub(1);
            if *n == 0 {
                self.future.remove(&tick);
            }
        }
    }
    fn advance(&mut self, now: u64) {
        while self
            .future
            .first_key_value()
            .is_some_and(|(t, _)| *t <= now)
        {
            if let Some((_, count)) = self.future.pop_first() {
                self.totals.backlog += count;
            }
        }
        self.totals.peak_backlog = self.totals.peak_backlog.max(self.totals.backlog);
    }
}

impl GameState {
    pub fn intelligence_diagnostics(&self) -> IntelligenceDiagnostics {
        let i = &self.intelligence;
        IntelligenceDiagnostics {
            summary_reads: self.intelligence_work.reads.load(Ordering::Relaxed),
            due: i.due.len(),
            controllers: i.controllers.len(),
            requests: i.requests.outgoing.len(),
            ..self.intelligence_work.totals
        }
    }
    pub fn reset_intelligence_diagnostics(&mut self) {
        self.intelligence_work = Default::default();
        let now = self.clock.elapsed().value();
        for &(tick, _) in &self.intelligence.due {
            self.intelligence_work.schedule(tick, now);
        }
        self.intelligence_work.advance(now);
    }
    pub(super) fn record_intelligence_reads(&self, n: u64) {
        self.intelligence_work.reads.fetch_add(n, Ordering::Relaxed);
    }
    pub(super) fn record_intelligence_submission(&mut self, success: bool) {
        self.intelligence_work.totals.submissions += 1;
        self.intelligence_work.totals.rejected += u64::from(!success);
    }
    pub(super) fn unschedule(&mut self, id: FormationId, tick: u64) {
        if self.intelligence.due.remove(&(tick, id)) {
            self.intelligence_work
                .remove(tick, self.clock.elapsed().value());
        }
    }
    pub(super) fn schedule_review(&mut self, id: FormationId, next: u64) {
        let Some(c) = self.intelligence.controllers.get_mut(&id) else {
            return;
        };
        let old = std::mem::replace(&mut c.next, next);
        self.unschedule(id, old);
        self.intelligence.due.insert((next, id));
        self.intelligence_work
            .schedule(next, self.clock.elapsed().value());
    }
    pub(crate) fn wake_commander(&mut self, id: FormationId) {
        let Some(c) = self.intelligence.controllers.get(&id) else {
            return;
        };
        let due = c.earliest.max(self.clock.elapsed().value());
        if due < c.next {
            self.intelligence_work.totals.affected += 1;
            self.schedule_review(id, due);
        }
    }

    pub(in crate::state) fn process_commander_intelligence(&mut self, changed: &mut Vec<UnitId>) {
        let now = self.clock.elapsed().value();
        self.intelligence_work.advance(now);
        self.refresh_intelligence_hierarchy();
        self.complete_intelligence_observations(changed);
        self.expire_requests(now);
        self.intelligence_work.advance(now);
        let mut submitted = 0;
        for _ in 0..EVALUATIONS {
            let Some(&(tick, id)) = self.intelligence.due.first() else {
                break;
            };
            if tick > now || submitted == SUBMISSIONS {
                break;
            }
            let Some(mut decision) = self.evaluate_commander(id) else {
                self.remove_controller(id);
                continue;
            };
            self.intelligence_work.totals.evaluations += 1;
            self.intelligence_work.totals.candidates += decision.candidates.len() as u64;
            let delay = utility::interval(
                decision.assessment.kind,
                self.intelligence.controllers.len(),
                id,
            );
            let Some(c) = self.intelligence.controllers.get_mut(&id) else {
                break;
            };
            c.earliest = now.saturating_add(MIN_REVIEW);
            if let Some(response) = &mut c.response {
                if !response.applies(&decision.assessment) {
                    c.response = None;
                } else if decision.assessment.shortage().is_some()
                    || decision.assessment.projection_pending
                {
                    response.clear_since = None;
                } else if now.saturating_sub(*response.clear_since.get_or_insert(now))
                    >= utility::COMMITMENT
                {
                    c.response = None;
                }
            }
            let delegated = c.policy.mode == CommanderMode::Delegated;
            let mut next = now.saturating_add(delay);
            for deadline in [c.commitment, c.retry] {
                if deadline > now {
                    next = next.min(deadline);
                }
            }
            if let Some(old) = &c.decision
                && old.same_proposal(&decision)
            {
                if old.outcome == DecisionOutcome::Dismissed && now < c.retry {
                    decision.outcome = DecisionOutcome::Dismissed;
                }
                if old.outcome == decision.outcome {
                    decision.id = old.id;
                }
            }
            if decision.id == 0 {
                self.intelligence.serial = self.intelligence.serial.saturating_add(1);
                decision.id = self.intelligence.serial;
            }
            self.schedule_review(id, next);
            self.reconcile_report(&decision);
            if delegated && decision.can_approve() {
                submitted += 1;
                self.admit_proposal(&mut decision, true, changed);
            }
            if let Some(c) = self.intelligence.controllers.get_mut(&id) {
                c.decision = Some(decision);
            }
        }
        if submitted != 0 {
            changed.sort_unstable();
            changed.dedup();
        }
    }
}

impl IntelligenceDecision {
    /// Re-score on every approval. Irrelevant changes (e.g. a national pool
    /// increment) need not invalidate unchanged authority and identical intent.
    pub(super) fn same_proposal(&self, other: &Self) -> bool {
        let a = &self.assessment;
        let b = &other.assessment;
        self.action == other.action
            && self.reason == other.reason
            && self.request == other.request
            && self.membership == other.membership
            && a.source == b.source
            && a.source_owner == b.source_owner
            && a.superior == b.superior
            && a.generation == b.generation
            && a.offensive == b.offensive
            && a.reserves == b.reserves
            && a.pending_handoff == b.pending_handoff
            && a.manual_orders == b.manual_orders
            && a.in_combat == b.in_combat
            && a.fallback == b.fallback
    }
}
