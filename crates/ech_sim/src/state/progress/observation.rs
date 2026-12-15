use super::*;
use crate::{
    OffensiveDecisionReason as Decision, OffensiveExploitationHaltReason as Halt,
    OffensiveLocalRole as Role, OffensiveParticipant, OffensiveParticipantStatus as Status,
    OffensivePlanStatus, SupplyAccessReason,
};

// V1 flags sustained operational shortages at the same stock fraction as
// command intelligence. No combat modifier or movement rule is applied here.
const LOW_STOCK_PERCENT: u64 = 30;

#[derive(Default)]
struct Activity {
    active: usize,
    eligible: usize,
    protected: usize,
    exhausted: usize,
    unsupported: usize,
    reorganising: bool,
    issued: bool,
}

fn secondary_components(
    topology: Option<&crate::EffectiveFrontageTopology>,
) -> Vec<FrontComponentId> {
    topology
        .into_iter()
        .flat_map(|t| {
            t.components
                .iter()
                .filter(|c| Some(c.id) != t.primary)
                .map(|c| c.id)
        })
        .collect()
}

impl GameState {
    pub(super) fn observe_operation(
        &self,
        id: OffensivePlanId,
        display: bool,
    ) -> Option<OperationalProgress> {
        let plan = self.offensive_plan(id)?;
        let master = self.committed_frontage_topology(plan.source);
        let mut report = OperationalProgress {
            primary: master.and_then(|t| t.primary),
            secondary: secondary_components(master),
            generation: master.map(|t| t.generation),
            objectives: plan.objective_cells.len(),
            held: self.controlled_objectives(plan),
            delegated: self
                .army_delegation(plan.source)
                .map_or(0, |d| d.child_objectives.len()),
            ..Default::default()
        };
        let mut activity = Activity::default();
        for lane in self.execution_plans(plan) {
            let e = &lane.execution;
            let topology = self.committed_frontage_topology(lane.source);
            if let Some(line) = self.front_line_order(lane.source) {
                report.authorised += line.deployment().unit_ids().len();
                report.assigned += line.deployment().assignments().len();
            }
            let block = e
                .suspended
                .or_else(|| match self.offensive_plan_status(lane.id) {
                    Some(OffensivePlanStatus::Blocked(reason)) => Some(reason),
                    _ => None,
                });
            let held_back = self
                .reserve_formation(lane.owner)
                .is_some_and(|r| r.committed.len() < r.participants.len());
            if e.phase == Phase::Active {
                activity.reorganising |= matches!(
                    e.reorganisation.lifecycle,
                    OffensiveLifecycle::Culminated | OffensiveLifecycle::Reorganising
                );
                activity.issued |= e.last_inputs.is_some();
                if display {
                    let (ticks, count) = self.progress.window(lane.id);
                    if report.active_lanes == 0 {
                        report.quiet_ticks = ticks;
                        report.observations = count;
                    } else {
                        report.quiet_ticks = report.quiet_ticks.min(ticks);
                        report.observations = report.observations.min(count);
                    }
                }
                report.active_lanes += 1;
            }
            report.pending +=
                usize::from(block == Some(OffensivePlanBlockReason::SourcePendingProjection));
            report.failed_contacts += e.failed_contacts.len();
            report.breaches += e.breakthroughs.breaches.len();
            let before = report.participants;
            for p in &e.participants {
                if p.status != Status::Removed && self.unit(p.unit_id).is_some_and(Unit::is_on_map)
                {
                    report.observe_participant(self, lane, p, display, &mut activity);
                }
            }
            report.lanes.push(ProgressLane {
                plan: lane.id,
                owner: lane.owner,
                source: lane.source,
                phase: e.phase,
                lifecycle: e.reorganisation.lifecycle,
                block,
                primary: topology.and_then(|t| t.primary),
                secondary: secondary_components(topology),
                generation: topology.map(|t| t.generation),
                participants: report.participants - before,
                held_back,
            });
        }
        report.reason = report.classify(plan.execution.phase, &activity);
        Some(report)
    }

    pub(super) fn controlled_objectives(&self, plan: &OffensivePlan) -> usize {
        plan.objective_cells
            .iter()
            .filter(|&&c| self.control_at(c) == Some(TerritorialControl::Controlled(plan.faction)))
            .count()
    }
}

impl OperationalProgress {
    fn observe_participant(
        &mut self,
        game: &GameState,
        lane: &OffensivePlan,
        p: &OffensiveParticipant,
        display: bool,
        activity: &mut Activity,
    ) {
        let id = p.unit_id;
        let Some(unit) = game.unit(id) else { return };
        let e = &lane.execution;
        self.participants += 1;
        let ready = game.offensive_ready(id, e.posture);
        self.ready += usize::from(ready);
        self.recovering += usize::from(!ready);
        self.satisfied += usize::from(p.status == Status::Satisfied);
        let manual = game.defensive_manual(id);
        let protected = manual
            || game.has_offensive_manual_override(lane.id, id)
            || game.coherent_reserve_holds(id)
            || game.fallback_holds_unit(lane.source, id);
        self.manual += usize::from(manual);
        self.protected += usize::from(protected);
        self.reserves += usize::from(e.reserves.selected.contains(&id));
        self.committed += usize::from(e.breakthroughs.is_committed(id));
        let at_limit = e
            .breakthroughs
            .commitments
            .get(&id)
            .is_some_and(|c| c.halt_reason == Some(Halt::DepthLimit));
        self.depth_limited += usize::from(at_limit);
        match p.decision.role {
            Role::Attack => self.attack += 1,
            Role::Support => self.support += 1,
            Role::Hold => self.holding += 1,
            Role::Reserve if !e.breakthroughs.is_committed(id) => self.waiting += 1,
            Role::Reserve => {}
        }
        self.observe_stock(game, unit, display);
        let failed = p.status == Status::Failed || p.decision.reason == Decision::FailedContact;
        self.failed += usize::from(failed);
        self.stronger += usize::from(p.decision.reason == Decision::InsufficientEstimatedStrength);
        self.no_approach += usize::from(matches!(
            p.decision.reason,
            Decision::NoLegalApproach
                | Decision::NoLegalTarget
                | Decision::OutsideLocalResponsibility
        ));
        let mut outstanding = false;
        for &cell in &p.objectives {
            if game.control_at(cell) != Some(TerritorialControl::Controlled(lane.faction)) {
                outstanding = true;
                let distance = unit.position().distance_to(cell);
                self.distance = Some(self.distance.map_or(distance, |old| old.min(distance)));
                if game
                    .map()
                    .get(cell)
                    .is_none_or(|tile| !tile.is_traversable())
                {
                    activity.unsupported += 1;
                }
            }
        }
        if e.phase != Phase::Active || p.status == Status::Satisfied {
            return;
        }
        activity.active += 1;
        activity.protected += usize::from(protected);
        activity.exhausted += usize::from(failed);
        if p.decision.reason == Decision::OutsideLocalResponsibility {
            activity.unsupported += 1;
        }
        if !protected
            && ready
            && outstanding
            && !failed
            && !at_limit
            && !matches!(
                p.decision.reason,
                Decision::FrontageSafety | Decision::OperationalReserve
            )
        {
            activity.eligible += 1;
        }
        self.engaged += usize::from(game.engagement_for_unit(id).is_some());
        if let Some(order) = game.order(id).filter(|order| {
            order.source() == (MovementPlanSource::OffensivePlan { plan_id: lane.id })
                && order.status().is_active()
        }) {
            self.routes += 1;
            self.queued += order.waypoint_count();
            self.blocked += usize::from(order.status() == OrderStatus::Blocked);
            self.capacity_blocks += usize::from(matches!(
                order.block_reason(),
                Some(MovementBlockReason::OccupiedEdge { .. })
            ));
            self.moving += usize::from(
                order.status() == OrderStatus::Moving
                    && p.status == Status::Advancing
                    && !protected,
            );
        }
    }

    fn observe_stock(&mut self, game: &GameState, unit: &Unit, display: bool) {
        let Some(config) = game.supply_config() else {
            return;
        };
        let Some(stock) = game.supply.stocks.get(&unit.id()) else {
            return;
        };
        let current = u64::from(stock.stock);
        let capacity = u64::from(config.capacity(unit.role()));
        self.stock += current;
        self.capacity += capacity;
        self.low_supply += usize::from(current * 100 < capacity * LOW_STOCK_PERCENT);
        if display && let Some(status) = game.unit_supply_status(unit.id()) {
            match status.reason {
                SupplyAccessReason::Connected => {}
                SupplyAccessReason::Pending => self.access_pending += 1,
                _ => self.unconnected += 1,
            }
        }
    }

    fn classify(&self, phase: Phase, activity: &Activity) -> ProgressReason {
        use ProgressReason as R;
        let invalid = self.lanes.len() < self.delegated
            || self
                .lanes
                .iter()
                .any(|l| l.phase != Phase::Completed && l.block.is_some());
        match phase {
            Phase::Planned => return R::Planned,
            Phase::Completed => return R::Completed,
            Phase::Active
                if self.delegated > 0
                    && !self.secondary.is_empty()
                    && self.active_lanes == 0
                    && invalid =>
            {
                return R::SplitFront;
            }
            Phase::Paused if !invalid => return R::Paused,
            _ => {}
        }
        if self.engaged > 0 {
            R::Combat
        } else if invalid {
            R::Topology
        } else if self.moving > 0 {
            R::Advancing
        } else if self.active_lanes == 0 && self.lanes.iter().any(|l| l.phase == Phase::Paused) {
            R::Paused
        } else if self.participants == 0 {
            R::NoParticipants
        } else if activity.active > 0 && activity.protected == activity.active {
            R::Protected
        } else if activity.exhausted > 0 && activity.eligible == 0 {
            R::FailedContacts
        } else if self.capacity > 0 && self.stock * 100 < self.capacity * LOW_STOCK_PERCENT {
            R::Supply
        } else if activity.reorganising || self.ready == 0 {
            R::Recovering
        } else if self.stronger > 0 {
            R::StrongerDefence
        } else if activity.unsupported > 0 {
            R::UnsupportedObjective
        } else if self.depth_limited > 0 && activity.eligible == 0 {
            R::ExploitationLimit
        } else if self.lanes.iter().any(|l| l.held_back) && activity.active == 0 {
            R::Protected
        } else if !activity.issued || self.routes > self.blocked {
            R::Waiting
        } else if activity.eligible == 0 {
            R::NoEligibleAttackers
        } else if self.quiet_ticks >= history::STALL_TICKS
            && self.observations >= history::MIN_SAMPLES
        {
            R::Stalled
        } else {
            R::Waiting
        }
    }
}
