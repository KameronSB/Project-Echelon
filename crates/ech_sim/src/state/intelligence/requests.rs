//! At most one open report per sender. Forwarding is another explicit
//! decision, one effective reporting link at a time.
use super::*;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum RequestKind {
    Support,
    Reserve,
    Review,
}
impl fmt::Display for RequestKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Support => "reinforcements",
            Self::Reserve => "reserve commitment",
            Self::Review => "frontage review",
        })
    }
}
labels!(RequestStatus {
    Pending => "Pending", Blocked => "Blocked", Accepted => "Accepted",
    Declined => "Declined", Resolved => "Resolved", Withdrawn => "Withdrawn", Expired => "Expired"
});
impl RequestStatus {
    pub fn is_open(self) -> bool {
        matches!(self, Self::Pending | Self::Blocked | Self::Accepted)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct CommanderRequest {
    pub id: u64,
    pub from: FormationId,
    pub to: FormationId,
    pub kind: RequestKind,
    pub priority: u8,
    pub reason: IntelligenceReason,
    pub created: u64,
    pub reviewed: Option<u64>,
    pub status: RequestStatus,
    pub resolution: Option<IntelligenceReason>,
    /// Original report if a higher command was asked to help.
    pub supporting: Option<u64>,
}

type Inbox = BTreeMap<FormationId, BTreeSet<(Reverse<u8>, u64)>>;
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct Requests {
    records: BTreeMap<u64, CommanderRequest>,
    pub(super) outgoing: BTreeMap<FormationId, u64>,
    incoming: Inbox,
    related: BTreeMap<FormationId, BTreeSet<u64>>,
    deadlines: BTreeSet<(u64, u64)>,
    closed: std::collections::VecDeque<u64>,
}

const HISTORY: usize = 128;
use IntelligenceReason as R;
use RequestStatus as S;

impl Requests {
    pub(super) fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
    pub(super) fn first(&self, to: FormationId) -> Option<&CommanderRequest> {
        let (_, id) = self.incoming.get(&to)?.first()?;
        self.records.get(id)
    }
    fn insert(&mut self, r: CommanderRequest) {
        self.outgoing.insert(r.from, r.id);
        self.incoming
            .entry(r.to)
            .or_default()
            .insert((Reverse(r.priority), r.id));
        self.deadlines
            .insert((r.created.saturating_add(utility::REQUEST_LIFE), r.id));
        for id in [r.from, r.to] {
            self.related.entry(id).or_default().insert(r.id);
        }
        self.records.insert(r.id, r);
    }
    fn close(&mut self, r: &CommanderRequest) {
        self.outgoing.remove(&r.from);
        self.deadlines
            .remove(&(r.created.saturating_add(utility::REQUEST_LIFE), r.id));
        self.closed.push_back(r.id);
        if self.closed.len() > HISTORY
            && let Some(old) = self
                .closed
                .pop_front()
                .and_then(|n| self.records.remove(&n))
        {
            for id in [old.from, old.to] {
                if let Some(ids) = self.related.get_mut(&id) {
                    ids.remove(&old.id);
                    if ids.is_empty() {
                        self.related.remove(&id);
                    }
                }
            }
        }
    }
}

impl GameState {
    pub fn commander_requests(
        &self,
        formation: FormationId,
    ) -> impl Iterator<Item = &CommanderRequest> {
        let q = &self.intelligence.requests;
        q.related
            .get(&formation)
            .into_iter()
            .flat_map(|ids| ids.iter().rev())
            .filter_map(|id| q.records.get(id))
    }
    pub(super) fn can_report(&self, from: FormationId, to: Option<FormationId>) -> bool {
        let Some(to) = to else { return false };
        self.commander_eligible(to)
            && self.command_formation_country(from) == self.command_formation_country(to)
            && self
                .oob
                .effective_parent(from, self.clock.elapsed())
                .is_some_and(|f| f.id() == to)
            && !self.branch_handoff_pending(from)
            && !self.branch_handoff_pending(to)
    }
    pub(super) fn report_still_needed(&self, id: FormationId, n: u64) -> bool {
        let mut current = Some(n);
        while let Some(key) = current {
            let Some(r) = self.intelligence.requests.records.get(&key) else {
                return false;
            };
            if !r.status.is_open()
                || (key == n && r.to != id)
                || self.clock.elapsed().value() >= r.created.saturating_add(utility::REQUEST_LIFE)
                || !self.can_report(r.from, Some(r.to))
            {
                return false;
            }
            let Some(sender) = self.intelligence.controllers.get(&r.from) else {
                return false;
            };
            if r.supporting.is_none() {
                return self
                    .observe_command(sender.faction, r.from)
                    .is_some_and(|a| {
                        !a.pending_handoff
                            && (a.source.is_none() || a.geometry_valid)
                            && a.shortage() == Some(r.reason)
                    });
            }
            current = r.supporting;
        }
        false
    }
    pub(super) fn submit_report(&mut self, d: &IntelligenceDecision, kind: RequestKind) -> bool {
        let a = &d.assessment;
        let Some(to) = a.superior else { return false };
        if !self.can_report(a.formation, Some(to))
            || self
                .intelligence
                .requests
                .outgoing
                .contains_key(&a.formation)
        {
            return false;
        }
        let priority = match d.reason {
            R::Gaps | R::Readiness => 3,
            R::Supply | R::Subordinate => 2,
            _ => 1,
        };
        self.intelligence.requests.insert(CommanderRequest {
            id: d.id,
            from: a.formation,
            to,
            kind,
            priority,
            reason: d.reason,
            created: self.clock.elapsed().value(),
            reviewed: None,
            status: S::Pending,
            resolution: None,
            supporting: d.request,
        });
        if let Some(child) = d.request {
            self.review_report(child, S::Accepted, R::Escalated);
        }
        self.wake_commander(to);
        true
    }

    /// A resolution flows back along just the referring chain. A withdrawal
    /// also cancels a still-open referral based solely on the superseded need.
    pub(super) fn review_report(&mut self, id: u64, status: S, reason: R) {
        let now = self.clock.elapsed().value();
        let mut pending = vec![id];
        while let Some(n) = pending.pop() {
            let q = &mut self.intelligence.requests;
            let Some(report) = q.records.get_mut(&n).filter(|r| r.status.is_open()) else {
                continue;
            };
            if report.status == status && report.resolution == Some(reason) {
                continue;
            }
            report.reviewed = Some(now);
            report.status = status;
            report.resolution = Some(reason);
            let r = report.clone();
            if status != S::Blocked
                && let Some(inbox) = q.incoming.get_mut(&r.to)
            {
                inbox.remove(&(Reverse(r.priority), r.id));
                if inbox.is_empty() {
                    q.incoming.remove(&r.to);
                }
            }
            if !status.is_open() {
                if let Some(child) = r.supporting {
                    pending.push(child);
                }
                if let Some(higher) = q.outgoing.get(&r.to).and_then(|id| q.records.get(id))
                    && higher.supporting == Some(n)
                {
                    pending.push(higher.id);
                }
                q.close(&r);
                self.wake_commander(r.to);
                if let Some(c) = self.intelligence.controllers.get_mut(&r.from) {
                    c.retry = c.retry.max(now.saturating_add(utility::BACKOFF));
                }
            }
            self.wake_commander(r.from);
        }
    }
    pub(super) fn expire_requests(&mut self, now: u64) {
        for _ in 0..utility::EXPIRATIONS {
            let Some(&(tick, id)) = self.intelligence.requests.deadlines.first() else {
                break;
            };
            if tick > now {
                break;
            }
            self.review_report(id, S::Expired, R::Expired);
        }
    }
    pub(super) fn withdraw_invalid_reports(&mut self) {
        let invalid = self
            .intelligence
            .requests
            .outgoing
            .values()
            .filter_map(|n| {
                let r = self.intelligence.requests.records.get(n)?;
                (!self.can_report(r.from, Some(r.to))).then_some(*n)
            })
            .collect::<Vec<_>>();
        for id in invalid {
            self.review_report(id, S::Withdrawn, R::Withdrawn);
        }
    }
    pub(super) fn reconcile_report(&mut self, d: &IntelligenceDecision) {
        let a = &d.assessment;
        if let Some(&id) = self.intelligence.requests.outgoing.get(&a.formation)
            && let Some(r) = self.intelligence.requests.records.get(&id)
        {
            if !self.can_report(a.formation, Some(r.to)) || a.pending_handoff {
                self.review_report(id, S::Withdrawn, R::Withdrawn);
            } else if a.shortage().is_none() && r.supporting.is_none() && !a.projection_pending {
                self.review_report(id, S::Resolved, R::Relieved);
            } else if r.supporting.is_none()
                && a.shortage()
                    .is_some_and(|reason| (reason == R::Supply) != (r.reason == R::Supply))
            {
                self.review_report(id, S::Withdrawn, R::Withdrawn);
            }
        }
        if let Some(id) = self.intelligence.requests.first(a.formation).map(|r| r.id)
            && !d.can_approve()
        {
            self.review_report(
                id,
                S::Blocked,
                if matches!(d.outcome, DecisionOutcome::Blocked) {
                    d.reason
                } else {
                    R::NoReserve
                },
            );
        }
    }
    pub(super) fn validate_requests(&self) -> bool {
        let q = &self.intelligence.requests;
        let mut rebuilt = Requests {
            closed: q.closed.clone(),
            ..Default::default()
        };
        let closed = q.closed.iter().copied().collect::<BTreeSet<_>>();
        let now = self.clock.elapsed().value();
        if closed.len() != q.closed.len()
            || closed.len() > HISTORY
            || closed.iter().any(|id| !q.records.contains_key(id))
        {
            return false;
        }
        for (&id, r) in &q.records {
            if id == 0
                || id != r.id
                || id > self.intelligence.serial
                || r.created > now
                || r.reviewed.is_some_and(|v| v < r.created || v > now)
                || r.status.is_open() == closed.contains(&id)
            {
                return false;
            }
            if r.status.is_open() {
                if !self.intelligence.controllers.contains_key(&r.from)
                    || !self.can_report(r.from, Some(r.to))
                    || r.supporting.is_some_and(|child| {
                        child >= id
                            || q.records
                                .get(&child)
                                .is_none_or(|s| s.to != r.from || s.status != S::Accepted)
                    })
                    || rebuilt.outgoing.contains_key(&r.from)
                {
                    return false;
                }
                rebuilt.insert(r.clone());
                if r.status == S::Accepted {
                    if q.outgoing
                        .get(&r.to)
                        .and_then(|i| q.records.get(i))
                        .is_none_or(|s| s.supporting != Some(id))
                    {
                        return false;
                    }
                    if let Some(boxed) = rebuilt.incoming.get_mut(&r.to) {
                        boxed.remove(&(Reverse(r.priority), id));
                        if boxed.is_empty() {
                            rebuilt.incoming.remove(&r.to);
                        }
                    }
                }
            } else {
                rebuilt.records.insert(id, r.clone());
                for f in [r.from, r.to] {
                    rebuilt.related.entry(f).or_default().insert(id);
                }
            }
        }
        &rebuilt == q
    }
}
