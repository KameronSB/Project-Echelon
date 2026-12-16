//! A small, disposable clock for the player's inspector only.
//! No commander consumes these observations, even on a newly loaded game.
use super::*;
use crate::OffensiveParticipantStatus as Status;
use std::ops::Bound::{Excluded, Unbounded};

// Observation policy V1. Six unchanged eight-tick intervals span 12 hours.
// A saturated observer skips a window rather than infer a stall from missing data.
const INTERVAL: u64 = 8;
pub(super) const STALL_TICKS: u64 = 48;
pub(super) const MIN_SAMPLES: u16 = (STALL_TICKS / INTERVAL + 1) as u16;
const LANES_PER_SAMPLE: usize = 16;
const MAX_PARTICIPANTS: usize = 128;
const MAX_OBJECTIVES: usize = 128;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Sample {
    held: usize,
    generation: u64,
    positions: Vec<(UnitId, MicroHexCoord, Option<TravelTicks>)>,
}

#[derive(Clone, Debug)]
struct Window {
    latest: Sample,
    at: u64,
    count: u16,
}

#[derive(Clone, Debug, Default)]
pub(in crate::state) struct DisplayHistory {
    windows: BTreeMap<OffensivePlanId, Window>,
    cursor: Option<OffensivePlanId>,
}

impl DisplayHistory {
    pub(in crate::state) fn forget(&mut self, id: OffensivePlanId) {
        self.windows.remove(&id);
    }

    pub(super) fn window(&self, id: OffensivePlanId) -> (u64, u16) {
        self.windows.get(&id).map_or((0, 0), |w| {
            (u64::from(w.count.saturating_sub(1)) * INTERVAL, w.count)
        })
    }

    fn record(&mut self, id: OffensivePlanId, latest: Sample, at: u64) {
        let count = self
            .windows
            .get(&id)
            .filter(|w| w.at.saturating_add(INTERVAL) == at && w.latest == latest)
            .map_or(1, |w| w.count.saturating_add(1).min(MIN_SAMPLES));
        self.windows.insert(id, Window { latest, at, count });
    }
}

impl GameState {
    /// Display only. The last complete observation window recorded no change
    /// in this lane. Missing, skipped and post-load samples give no evidence.
    #[must_use]
    pub fn offensive_lane_quiet(&self, id: OffensivePlanId) -> bool {
        self.progress.windows.get(&id).is_some_and(|window| {
            window.count >= MIN_SAMPLES
                && self.clock.elapsed().value().saturating_sub(window.at) < INTERVAL
        })
    }

    pub(in crate::state) fn sample_display_progress(&mut self) {
        let now = self.clock.elapsed().value();
        if self.offensive.active.is_empty() || !now.is_multiple_of(INTERVAL) {
            return;
        }
        let start = self.progress.cursor.map_or(Unbounded, Excluded);
        let lanes = self
            .offensive
            .active
            .range((start, Unbounded))
            .chain(&self.offensive.active)
            .take(LANES_PER_SAMPLE.min(self.offensive.active.len()))
            .copied()
            .collect::<Vec<_>>();
        self.progress.cursor = lanes.last().copied();
        for id in lanes {
            if let Some(sample) = self.display_sample(id) {
                self.progress.record(id, sample, now);
            } else {
                self.progress.forget(id);
            }
        }
    }

    fn display_sample(&self, id: OffensivePlanId) -> Option<Sample> {
        let plan = self.offensive_plan(id)?;
        let e = &plan.execution;
        if e.phase != Phase::Active
            || e.participants.len() > MAX_PARTICIPANTS
            || plan.objective_cells.len() > MAX_OBJECTIVES
            || e.reorganisation.lifecycle != OffensiveLifecycle::Executing
            || e.suspended.is_some()
        {
            return None;
        }
        let topology = self.committed_frontage_topology(plan.source)?;
        if topology.unresolved.is_some() || topology.primary != plan.source_component {
            return None;
        }
        let mut positions = Vec::with_capacity(e.participants.len());
        for p in &e.participants {
            let unit = p.unit_id;
            if p.status == Status::Removed || self.defensive_manual(unit) {
                continue;
            }
            if self.engagement_for_unit(unit).is_some() {
                return None;
            }
            let travel = self
                .order(unit)
                .filter(|o| {
                    o.status() == OrderStatus::Moving
                        && o.source() == (MovementPlanSource::OffensivePlan { plan_id: id })
                })
                .and_then(MovementOrder::active_route)
                .map(crate::ActiveRouteLeg::progress_ticks);
            positions.push((unit, self.unit(unit)?.position(), travel));
        }
        (!positions.is_empty()).then(|| Sample {
            held: self.controlled_objectives(plan),
            generation: topology.generation,
            positions,
        })
    }
}
