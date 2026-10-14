//! Opt-in command selection from completed own supply observations. This adds
//! no stock, transport, movement, combat or territorial rule.
use super::*;
use crate::{SupplyAccessReason, SupplySourceId};
use std::collections::BTreeSet;

/// Immutable v1 tuning, bound separately from the legacy commander/save schema.
pub struct LogisticsCommanderRules;
impl LogisticsCommanderRules {
    pub const VERSION: u16 = 1;
    pub const ENTER_PERCENT: u32 = 25;
    pub const EXIT_PERCENT: u32 = 50;
    pub const COOLDOWN_TICKS: u64 = 16;
    pub const LOCAL_RADIUS: u32 = crate::movement::LOCAL_MOVEMENT_RADIUS;
    pub const MAX_CANDIDATES: usize = 19;
    pub const MAX_PARTICIPANTS: usize = 64;

    #[must_use]
    pub fn fingerprint() -> String {
        let mut hash = blake3::Hasher::new();
        hash.update(b"ech-logistics-commander-v1\0");
        for value in [
            u64::from(Self::VERSION),
            u64::from(CommanderRules::VERSION),
            u64::from(Self::ENTER_PERCENT),
            u64::from(Self::EXIT_PERCENT),
            Self::COOLDOWN_TICKS,
            u64::from(Self::LOCAL_RADIUS),
            Self::MAX_CANDIDATES as u64,
            crate::movement::LOCAL_MOVEMENT_MAX_ROUTE_NODES as u64,
            Self::MAX_PARTICIPANTS as u64,
            CommanderRules::CADENCE,
            CommanderRules::MIN_RECONSIDERATION,
            CommanderRules::MAX_COMMANDS as u64,
            CommanderRules::STALL_TICKS,
            CommanderRules::RETRY_TICKS,
            CommanderRules::REGROUP_TICKS,
            u64::from(CommanderRules::MAX_ATTEMPTS),
            u64::from(CommanderRules::READINESS_PERCENT),
            CommanderRules::STRONG_DEFENCE_BATTALIONS as u64,
        ] {
            hash.update(&value.to_le_bytes());
        }
        hash.finalize().to_hex().to_string()
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum LogisticsUnitMode {
    Ready,
    Recovering,
}

/// A conditional trend from the latest actual cycle, never a refill promise.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum LogisticsForecast {
    AwaitingObservation,
    AccessUncertain,
    CutOff,
    ConnectedShortage,
    Replenishing,
    StockMaintained,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LogisticsUnitObservation {
    pub unit_id: UnitId,
    pub position: MicroHexCoord,
    pub cycle: u64,
    pub stock: u32,
    pub capacity: u32,
    /// Actual demand assessed at the last completed cycle, zero before cycle 1.
    pub last_demand: u32,
    pub next_activity_demand: u32,
    pub last_consumed: u32,
    pub last_refill: u32,
    pub source: Option<SupplySourceId>,
    pub access: SupplyAccessReason,
    /// Cached local access only; these positions guarantee no source allowance.
    pub supplied_positions: Vec<(MicroHexCoord, u32)>,
    /// Exact bounded local occupancy/control inputs for failed-route retries.
    pub local_input_fingerprint: Option<String>,
}

impl LogisticsUnitObservation {
    #[must_use]
    pub fn forecast(&self) -> LogisticsForecast {
        match self.access {
            SupplyAccessReason::Pending | SupplyAccessReason::FieldBudgetExceeded => {
                LogisticsForecast::AccessUncertain
            }
            SupplyAccessReason::NoConnection | SupplyAccessReason::SourceDisabled => {
                LogisticsForecast::CutOff
            }
            SupplyAccessReason::OffMap => LogisticsForecast::AwaitingObservation,
            SupplyAccessReason::Connected if self.cycle == 0 => {
                LogisticsForecast::AwaitingObservation
            }
            SupplyAccessReason::Connected if self.last_refill < self.last_demand => {
                LogisticsForecast::ConnectedShortage
            }
            SupplyAccessReason::Connected if self.last_refill > self.last_demand => {
                LogisticsForecast::Replenishing
            }
            SupplyAccessReason::Connected => LogisticsForecast::StockMaintained,
        }
    }

    /// If activity and observed delivery repeat, this many cycles exhaust the
    /// remaining stock. A changed route/activity/allowance invalidates the trend.
    #[must_use]
    pub fn conditional_cycles_to_empty(&self) -> Option<u32> {
        let net = self.last_demand.checked_sub(self.last_refill)?;
        (net > 0).then(|| self.stock.div_ceil(net))
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LogisticsUnitPolicy {
    pub mode: LogisticsUnitMode,
    pub entered_at: u64,
    pub reconsider_at: u64,
    pub observed_cycle: u64,
    pub previous_stock: u32,
    /// Actual refill and a rising stock sample after entering recovery.
    pub recovery_proven: bool,
    pub resupply_target: Option<MicroHexCoord>,
    pub resupply_origin: Option<MicroHexCoord>,
    pub resupply_attempts: u8,
    resupply_inputs: Vec<(MicroHexCoord, u32)>,
    resupply_input_fingerprint: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum LogisticsDecisionReason {
    StockedCommitment,
    RetainForReplenishment,
    LocalSuppliedPosition,
    RecoveryConfirmed,
    AccessUncertain,
    ProtectedDuty,
}

/// Developer-only trace. Normal encounter UI continues to show objective facts.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LogisticsDecision {
    pub tick: SimTick,
    pub reason: LogisticsDecisionReason,
    pub recovering: Vec<UnitId>,
    pub forecasts: Vec<(UnitId, LogisticsForecast)>,
    pub recovered: Vec<UnitId>,
    pub resupply_orders: Vec<UnitId>,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LogisticsCommanderWorkDiagnostics {
    pub observations: u64,
    pub candidate_cells: u64,
    pub decisions: u64,
    pub command_requests: u64,
    pub resupply_routes: u64,
    pub retained_orders: u64,
    pub route_nodes: u64,
    pub decision_nanoseconds: u64,
    pub observation_nanoseconds: u64,
    pub estimated_resident_bytes: usize,
}

#[derive(Clone, Debug, Default)]
struct LogisticsWork(LogisticsCommanderWorkDiagnostics);
impl PartialEq for LogisticsWork {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
impl Eq for LogisticsWork {}

/// Separately bound authority preserves the exact legacy EncounterCommander
/// schema. Completed inputs survive a cold-cache load without a phantom cutoff.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct LogisticsCommanderState {
    pub version: u16,
    pub completed_tick: Option<SimTick>,
    pub observations: BTreeMap<UnitId, LogisticsUnitObservation>,
    pub units: BTreeMap<UnitId, LogisticsUnitPolicy>,
    pub decisions: Vec<LogisticsDecision>,
    last_decision_cycle: Option<u64>,
    recovered: Vec<UnitId>,
    #[serde(skip)]
    work: LogisticsWork,
}

impl LogisticsCommanderState {
    /// Frozen-state validation deliberately needs no map, supply cache or solver.
    pub fn validate_saved(&self, encounter: &EncounterState, tick: SimTick) -> Result<(), String> {
        let ids = encounter
            .commander
            .participants
            .iter()
            .copied()
            .collect::<BTreeSet<_>>();
        if self.version != LogisticsCommanderRules::VERSION
            || ids.len() > LogisticsCommanderRules::MAX_PARTICIPANTS
            || self.units.keys().copied().collect::<BTreeSet<_>>() != ids
            || (tick != SimTick::ZERO && self.completed_tick != Some(tick))
            || self
                .completed_tick
                .is_some_and(|completed| completed > tick)
            || self.observations.iter().any(|(id, o)| {
                !ids.contains(id)
                    || o.unit_id != *id
                    || o.cycle > tick.value()
                    || o.capacity == 0
                    || o.capacity > 1_000_000
                    || o.stock > o.capacity
                    || o.last_demand > 1_000_000
                    || o.next_activity_demand > 1_000_000
                    || o.last_consumed > o.last_demand
                    || o.last_refill > 1_000_000
                    || o.local_input_fingerprint.as_ref().is_some_and(|value| {
                        value.len() != 64
                            || !value
                                .bytes()
                                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                    })
                    || (o.access == SupplyAccessReason::Connected) != o.source.is_some()
                    || o.supplied_positions.len() > LogisticsCommanderRules::MAX_CANDIDATES
                    || o.supplied_positions.iter().any(|(_, cost)| *cost > 256)
                    || {
                        let mut ordered = o.supplied_positions.clone();
                        ordered.sort_by_key(|(position, cost)| {
                            (*cost, o.position.distance_to(*position), *position)
                        });
                        ordered != o.supplied_positions
                    }
                    || o.supplied_positions.iter().any(|(p, _)| {
                        o.position.distance_to(*p)
                            > u64::from(LogisticsCommanderRules::LOCAL_RADIUS)
                    })
                    || o.supplied_positions
                        .iter()
                        .map(|(p, _)| *p)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != o.supplied_positions.len()
            })
            || self.units.values().any(|unit| {
                unit.entered_at > tick.value()
                    || unit.observed_cycle > tick.value()
                    || unit.reconsider_at
                        > tick
                            .value()
                            .saturating_add(LogisticsCommanderRules::COOLDOWN_TICKS)
                    || unit.previous_stock > 1_000_000
                    || unit.resupply_attempts > CommanderRules::MAX_ATTEMPTS
                    || unit
                        .resupply_input_fingerprint
                        .as_ref()
                        .is_some_and(|value| {
                            value.len() != 64
                                || !value
                                    .bytes()
                                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                        })
                    || unit.resupply_inputs.len() > LogisticsCommanderRules::MAX_CANDIDATES
                    || unit.resupply_inputs.iter().any(|(_, cost)| *cost > 256)
                    || unit
                        .resupply_inputs
                        .iter()
                        .map(|(p, _)| *p)
                        .collect::<BTreeSet<_>>()
                        .len()
                        != unit.resupply_inputs.len()
                    || unit.resupply_target.zip(unit.resupply_origin).is_some_and(
                        |(target, origin)| {
                            target.distance_to(origin)
                                > u64::from(LogisticsCommanderRules::LOCAL_RADIUS)
                        },
                    )
                    || unit.resupply_target.is_some() != unit.resupply_origin.is_some()
                    || (unit.mode == LogisticsUnitMode::Ready && unit.resupply_target.is_some())
            })
            || self.decisions.len() > 128
            || self
                .decisions
                .windows(2)
                .any(|pair| pair[0].tick >= pair[1].tick)
            || self.decisions.iter().any(|decision| {
                decision.tick > tick
                    || decision.forecasts.len() > ids.len()
                    || decision
                        .recovering
                        .iter()
                        .chain(&decision.recovered)
                        .chain(&decision.resupply_orders)
                        .chain(decision.forecasts.iter().map(|(id, _)| id))
                        .any(|id| !ids.contains(id))
                    || decision.resupply_orders.len() > CommanderRules::MAX_COMMANDS
            })
            || self.recovered.iter().any(|id| !ids.contains(id))
            || self
                .last_decision_cycle
                .is_some_and(|cycle| cycle > tick.value())
        {
            return Err(
                "invalid logistics commander version, roster or retained input history".into(),
            );
        }
        Ok(())
    }

    pub(super) fn can_commit(&self, id: UnitId) -> bool {
        self.units
            .get(&id)
            .is_some_and(|u| u.mode == LogisticsUnitMode::Ready)
            && self.observations.get(&id).is_some_and(|o| o.stock > 0)
    }

    pub(super) fn finish_decision(
        &mut self,
        encounter: &EncounterState,
        tick: u64,
        nodes: u64,
        elapsed: u64,
    ) {
        let resupply_orders = encounter
            .commander
            .decisions
            .last()
            .into_iter()
            .flat_map(|d| &d.commands)
            .filter_map(|feedback| match (&feedback.command, &feedback.result) {
                (
                    GameCommand::ReplaceLocalMovementPlan { unit_id, .. },
                    Ok(CommandResult::MovementPlanReplaced { .. }),
                ) => Some(*unit_id),
                _ => None,
            })
            .collect::<Vec<_>>();
        let recovering = self
            .units
            .iter()
            .filter_map(|(id, u)| (u.mode == LogisticsUnitMode::Recovering).then_some(*id))
            .collect::<Vec<_>>();
        let forecasts = self
            .observations
            .iter()
            .map(|(id, o)| (*id, o.forecast()))
            .collect::<Vec<_>>();
        let reason = if !self.recovered.is_empty() {
            LogisticsDecisionReason::RecoveryConfirmed
        } else if !resupply_orders.is_empty() {
            LogisticsDecisionReason::LocalSuppliedPosition
        } else if self.completed_tick.is_none()
            || forecasts
                .iter()
                .any(|(_, f)| *f == LogisticsForecast::AccessUncertain)
        {
            LogisticsDecisionReason::AccessUncertain
        } else if !recovering.is_empty() {
            LogisticsDecisionReason::RetainForReplenishment
        } else {
            LogisticsDecisionReason::StockedCommitment
        };
        if self.decisions.len() == 128 {
            self.decisions.remove(0);
        }
        self.decisions.push(LogisticsDecision {
            tick: SimTick::new(tick),
            reason,
            recovering,
            forecasts,
            recovered: std::mem::take(&mut self.recovered),
            resupply_orders,
        });
        self.work.0.decisions += 1;
        self.work.0.command_requests += encounter
            .commander
            .decisions
            .last()
            .map_or(0, |d| d.commands.len()) as u64;
        self.work.0.route_nodes = self.work.0.route_nodes.saturating_add(nodes);
        self.work.0.decision_nanoseconds = self.work.0.decision_nanoseconds.saturating_add(elapsed);
    }
}

impl GameState {
    /// Fresh-session opt-in only. Supply rules remain identical with this off.
    pub fn enable_logistics_commander(&mut self) -> Result<(), String> {
        let Some(encounter) = self.encounter.as_ref() else {
            return Err("logistics commander requires a playable encounter".into());
        };
        if self.clock().elapsed() != SimTick::ZERO
            || self.supply_config().is_none()
            || self.logistics_commander.is_some()
            || !encounter.commander.decisions.is_empty()
            || encounter.commander.participants.len() > LogisticsCommanderRules::MAX_PARTICIPANTS
        {
            return Err("logistics commander must be enabled on a fresh supply encounter".into());
        }
        let units = encounter
            .commander
            .participants
            .iter()
            .copied()
            .map(|id| {
                (
                    id,
                    LogisticsUnitPolicy {
                        mode: LogisticsUnitMode::Ready,
                        entered_at: 0,
                        reconsider_at: 0,
                        observed_cycle: 0,
                        previous_stock: self.unit_supply_status(id).map_or(0, |s| s.stock),
                        recovery_proven: false,
                        resupply_target: None,
                        resupply_origin: None,
                        resupply_attempts: 0,
                        resupply_inputs: Vec::new(),
                        resupply_input_fingerprint: None,
                    },
                )
            })
            .collect();
        self.logistics_commander = Some(LogisticsCommanderState {
            version: LogisticsCommanderRules::VERSION,
            completed_tick: None,
            observations: BTreeMap::new(),
            units,
            decisions: Vec::new(),
            last_decision_cycle: None,
            recovered: Vec::new(),
            work: LogisticsWork::default(),
        });
        Ok(())
    }

    /// Controlled comparison before the first tick; never changes supply inputs.
    pub fn disable_logistics_commander(&mut self) -> Result<(), String> {
        if self.clock().elapsed() != SimTick::ZERO {
            return Err("logistics policy comparison requires a fresh encounter".into());
        }
        self.logistics_commander = None;
        Ok(())
    }

    #[must_use]
    pub fn logistics_commander(&self) -> Option<&LogisticsCommanderState> {
        self.logistics_commander.as_ref()
    }

    #[must_use]
    pub fn logistics_commander_work_diagnostics(&self) -> LogisticsCommanderWorkDiagnostics {
        let Some(policy) = self.logistics_commander.as_ref() else {
            return LogisticsCommanderWorkDiagnostics::default();
        };
        let mut work = policy.work.0;
        work.estimated_resident_bytes = std::mem::size_of::<LogisticsCommanderState>()
            + policy
                .units
                .values()
                .map(|unit| {
                    std::mem::size_of::<LogisticsUnitPolicy>()
                        + 64
                        + unit.resupply_inputs.capacity()
                            * std::mem::size_of::<(MicroHexCoord, u32)>()
                        + unit
                            .resupply_input_fingerprint
                            .as_ref()
                            .map_or(0, String::capacity)
                })
                .sum::<usize>()
            + policy
                .observations
                .values()
                .map(|o| {
                    std::mem::size_of::<LogisticsUnitObservation>()
                        + 64
                        + o.supplied_positions.capacity()
                            * std::mem::size_of::<(MicroHexCoord, u32)>()
                        + o.local_input_fingerprint
                            .as_ref()
                            .map_or(0, String::capacity)
                })
                .sum::<usize>()
            + policy
                .decisions
                .iter()
                .map(|d| {
                    std::mem::size_of::<LogisticsDecision>()
                        + (d.recovering.capacity()
                            + d.recovered.capacity()
                            + d.resupply_orders.capacity())
                            * std::mem::size_of::<UnitId>()
                        + d.forecasts.capacity()
                            * std::mem::size_of::<(UnitId, LogisticsForecast)>()
                })
                .sum::<usize>();
        work
    }

    pub fn reset_logistics_commander_work_diagnostics(&mut self) {
        if let Some(policy) = self.logistics_commander.as_mut() {
            policy.work = LogisticsWork::default();
        }
    }

    pub(crate) fn validate_logistics_commander_snapshot(
        &self,
        policy: &LogisticsCommanderState,
    ) -> Result<(), String> {
        let encounter = self
            .encounter
            .as_ref()
            .ok_or("logistics commander lacks encounter authority")?;
        policy.validate_saved(encounter, self.clock().elapsed())?;
        let config = self
            .supply_config()
            .ok_or("logistics commander lacks supply authority")?;
        if policy.observations.iter().any(|(id, o)| {
            self.unit(*id).is_none_or(|unit| {
                unit.faction() != FactionId::SideB
                    || o.position != unit.position()
                    || o.capacity != config.capacity(unit.role())
                    || o.cycle != self.supply.cycle
                    || self.supply.stocks.get(id).is_none_or(|s| {
                        o.stock != s.stock
                            || o.last_demand != s.last_demand
                            || o.last_consumed != s.last_consumed
                            || o.last_refill != s.last_refill
                    })
                    || o.source.is_some_and(|id| {
                        !config
                            .sources
                            .iter()
                            .any(|source| source.id == id && source.faction == unit.faction())
                    })
                    || policy
                        .units
                        .get(id)
                        .and_then(|u| u.resupply_target)
                        .is_some_and(|target| {
                            !self.map().get(target).is_some_and(|t| t.is_traversable())
                                || encounter
                                    .commander
                                    .orders
                                    .get(id)
                                    .is_none_or(|order| order.target != target)
                        })
                    || o.supplied_positions.iter().any(|(p, cost)| {
                        *cost > 256 || !self.map().get(*p).is_some_and(|t| t.is_traversable())
                    })
            })
        }) {
            return Err("logistics observations do not match own supply authority".into());
        }
        if self.clock().elapsed() != SimTick::ZERO
            && policy.observations.keys().copied().collect::<BTreeSet<_>>()
                != policy
                    .units
                    .keys()
                    .copied()
                    .filter(|id| self.unit(*id).is_some())
                    .collect::<BTreeSet<_>>()
        {
            return Err("logistics completed observations omit retained own participants".into());
        }
        Ok(())
    }

    pub(crate) fn restore_logistics_commander(
        &mut self,
        mut policy: LogisticsCommanderState,
    ) -> Result<(), String> {
        self.validate_logistics_commander_snapshot(&policy)?;
        policy.work = LogisticsWork::default();
        self.logistics_commander = Some(policy);
        Ok(())
    }

    /// Called once after the completed supply phase; never by an inspector.
    pub(crate) fn record_logistics_supply_completed_tick(&mut self) {
        let Some(mut policy) = self.logistics_commander.take() else {
            return;
        };
        let started = std::time::Instant::now();
        let mut observations = BTreeMap::new();
        for id in policy.units.keys().copied() {
            let Some(unit) = self.unit(id) else {
                continue;
            };
            let Some(status) = self.unit_supply_status(id) else {
                continue;
            };
            let Some(stock) = self.supply.stocks.get(&id) else {
                continue;
            };
            let mut supplied_positions = Vec::new();
            let mut local_input_fingerprint = None;
            if matches!(
                status.reason,
                SupplyAccessReason::NoConnection | SupplyAccessReason::SourceDisabled
            ) && (policy
                .units
                .get(&id)
                .is_some_and(|u| u.mode == LogisticsUnitMode::Recovering)
                || u64::from(status.stock) * 100
                    <= u64::from(status.capacity)
                        * u64::from(LogisticsCommanderRules::ENTER_PERCENT))
                && let Some(local) = unit
                    .position()
                    .checked_within_radius(LogisticsCommanderRules::LOCAL_RADIUS)
            {
                let mut inputs = blake3::Hasher::new();
                inputs.update(b"ech-logistics-local-route-input-v1\0");
                for position in local {
                    policy.work.0.candidate_cells += 1;
                    inputs.update(&position.q().to_le_bytes());
                    inputs.update(&position.r().to_le_bytes());
                    inputs.update(&[u8::from(
                        self.has_hostile_adjacent(FactionId::SideB, position),
                    )]);
                    inputs.update(&[match self.control_at(position) {
                        None => 0,
                        Some(TerritorialControl::Neutral) => 1,
                        Some(TerritorialControl::Controlled(FactionId::SideA)) => 2,
                        Some(TerritorialControl::Controlled(FactionId::SideB)) => 3,
                    }]);
                    inputs.update(
                        &self
                            .remaining_capacity(position, FactionId::SideB)
                            .map_or(u16::MAX, |capacity| capacity.value())
                            .to_le_bytes(),
                    );
                    if self.control_at(position)
                        != Some(TerritorialControl::Controlled(FactionId::SideB))
                        || !self.map().get(position).is_some_and(|t| t.is_traversable())
                        || self
                            .supply
                            .cache
                            .blocked
                            .contains(&(FactionId::SideB, position))
                        || self
                            .remaining_capacity(position, FactionId::SideB)
                            .is_none_or(|capacity| capacity.value() < unit.stack_cost().value())
                    {
                        continue;
                    }
                    let cost = self
                        .supply
                        .config
                        .iter()
                        .flat_map(|config| &config.sources)
                        .filter(|source| source.faction == FactionId::SideB)
                        .filter_map(|source| self.supply.cache.fields.get(&source.id))
                        .filter(|field| field.active && !field.budget_exceeded)
                        .filter_map(|field| field.costs.get(&position).copied())
                        .min();
                    if let Some(cost) = cost {
                        supplied_positions.push((position, cost));
                    }
                }
                local_input_fingerprint = Some(inputs.finalize().to_hex().to_string());
            }
            supplied_positions.sort_by_key(|(position, cost)| {
                (*cost, unit.position().distance_to(*position), *position)
            });
            observations.insert(
                id,
                LogisticsUnitObservation {
                    unit_id: id,
                    position: unit.position(),
                    cycle: self.supply.cycle,
                    stock: status.stock,
                    capacity: status.capacity,
                    last_demand: stock.last_demand,
                    next_activity_demand: status.demand_per_cycle,
                    last_consumed: stock.last_consumed,
                    last_refill: status.last_refill,
                    source: status.source,
                    access: status.reason,
                    supplied_positions,
                    local_input_fingerprint,
                },
            );
            policy.work.0.observations += 1;
        }
        policy.observations = observations;
        policy.completed_tick = Some(self.clock().elapsed());
        policy.work.0.observation_nanoseconds = policy
            .work
            .0
            .observation_nanoseconds
            .saturating_add(started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        self.logistics_commander = Some(policy);
    }

    pub(super) fn refresh_logistics_modes(
        &self,
        encounter: &mut EncounterState,
        policy: &mut LogisticsCommanderState,
        tick: u64,
    ) -> bool {
        let cycle = self.supply.cycle;
        let changed = policy.last_decision_cycle != Some(cycle);
        policy.last_decision_cycle = Some(cycle);
        for (id, unit) in &mut policy.units {
            let Some(observation) = policy.observations.get(id) else {
                continue;
            };
            if unit.mode == LogisticsUnitMode::Ready
                && u64::from(observation.stock) * 100
                    <= u64::from(observation.capacity)
                        * u64::from(LogisticsCommanderRules::ENTER_PERCENT)
            {
                unit.mode = LogisticsUnitMode::Recovering;
                unit.entered_at = tick;
                unit.reconsider_at = tick.saturating_add(LogisticsCommanderRules::COOLDOWN_TICKS);
                unit.recovery_proven = false;
                unit.resupply_attempts = 0;
                unit.resupply_inputs.clear();
                unit.resupply_input_fingerprint = None;
            } else if unit.mode == LogisticsUnitMode::Recovering {
                if observation.cycle > unit.observed_cycle
                    && observation.last_refill > 0
                    && observation.stock > unit.previous_stock
                {
                    unit.recovery_proven = true;
                }
                if unit.recovery_proven
                    && tick >= unit.reconsider_at
                    && u64::from(observation.stock) * 100
                        >= u64::from(observation.capacity)
                            * u64::from(LogisticsCommanderRules::EXIT_PERCENT)
                {
                    unit.mode = LogisticsUnitMode::Ready;
                    unit.resupply_target = None;
                    unit.resupply_origin = None;
                    unit.resupply_attempts = 0;
                    unit.resupply_inputs.clear();
                    unit.resupply_input_fingerprint = None;
                    policy.recovered.push(*id);
                    // Route/approach attempts may resume only after proved actual
                    // replenishment. Explicit failed-contact latches stay below.
                    encounter.commander.retries.remove(id);
                    encounter.commander.approaches_tried = 0;
                    encounter.commander.reconsider_at = tick;
                    encounter.commander.last_progress_tick = tick;
                }
            }
            unit.observed_cycle = observation.cycle;
            unit.previous_stock = observation.stock;
        }
        changed
    }

    pub(super) fn encounter_owned_order_active(&self, id: UnitId, order: &CommanderOrder) -> bool {
        self.destination_intent(id).is_some_and(|intent| {
            intent.issued_at() == order.issued_at
                && intent.ultimate_destination() == Some(order.target)
                && intent.status().is_active()
        }) || self.order(id).is_some_and(|movement| {
            movement.issued_at() == order.issued_at
                && movement.destination() == Some(order.target)
                && movement.status().is_active()
        })
    }

    pub(super) fn logistics_unit_available(
        &self,
        objective: MicroHexCoord,
        commander: &EncounterCommander,
        id: UnitId,
    ) -> bool {
        let Some(unit) = self.unit(id) else {
            return false;
        };
        if commander.released.contains(&id)
            || unit.faction() != FactionId::SideB
            || !unit.is_on_map()
            || self.engagement_for_unit(id).is_some()
            || unit.position() == objective
            || self.relocation_owner(id).is_some()
        {
            return false;
        }
        if self.destination_intent(id).is_some_and(|intent| {
            matches!(
                intent.status(),
                DestinationIntentStatus::Failed {
                    reason: crate::DestinationIntentFailureReason::ContactAttackRejected
                        | crate::DestinationIntentFailureReason::CombatFailed { .. }
                }
            )
        }) {
            return false;
        }
        let owned = commander
            .orders
            .get(&id)
            .is_some_and(|order| self.encounter_owned_order_active(id, order));
        if !owned
            && (self
                .order(id)
                .is_some_and(|order| order.status().is_active())
                || self
                    .destination_intent(id)
                    .is_some_and(|intent| intent.status().is_active()))
        {
            return false;
        }
        // Conservatively retain every foreign coverage, fallback, reserve,
        // operation and point-holder lease. No coverage solver runs here.
        self.unit_duty(id).is_some_and(|duty| {
            duty.source.is_none()
                && duty.offensive.is_none()
                && duty.reserve_owner.is_none()
                && duty.controller.is_none()
                && (!duty.manual_protected || owned)
        })
    }

    pub(super) fn manage_logistics_recovery(
        &mut self,
        encounter: &mut EncounterState,
        decision: &mut CommanderDecision,
        policy: &mut LogisticsCommanderState,
    ) {
        let effective =
            self.effective_operational_manoeuvre_battalion_ids(encounter.opponent_formation);
        for id in encounter.commander.participants.clone() {
            if decision.commands.len() >= CommanderRules::MAX_COMMANDS {
                break;
            }
            let Some(mode) = policy.units.get(&id) else {
                continue;
            };
            if mode.mode != LogisticsUnitMode::Recovering
                || !effective.contains(&id)
                || !self.logistics_unit_available(
                    encounter.rules.objective,
                    &encounter.commander,
                    id,
                )
            {
                continue;
            }
            let Some(observation) = policy.observations.get(&id) else {
                continue;
            };
            if let Some(mode) = policy.units.get_mut(&id)
                && (mode.resupply_inputs != observation.supplied_positions
                    || mode.resupply_input_fingerprint != observation.local_input_fingerprint)
            {
                mode.resupply_inputs
                    .clone_from(&observation.supplied_positions);
                mode.resupply_attempts = 0;
                mode.resupply_input_fingerprint
                    .clone_from(&observation.local_input_fingerprint);
            }
            let Some(mode) = policy.units.get(&id) else {
                continue;
            };
            let owned = encounter.commander.orders.get(&id);
            if mode.resupply_target.is_some_and(|target| {
                owned.is_some_and(|order| {
                    order.target == target && self.encounter_owned_order_active(id, order)
                })
            }) {
                policy.work.0.retained_orders += 1;
                continue;
            }
            if decision.tick.value() >= mode.reconsider_at
                && mode.resupply_attempts < CommanderRules::MAX_ATTEMPTS
                && matches!(
                    observation.access,
                    SupplyAccessReason::NoConnection | SupplyAccessReason::SourceDisabled
                )
                && let Some((target, _)) = observation
                    .supplied_positions
                    .iter()
                    .find(|(target, _)| *target != observation.position)
                && self
                    .unit(id)
                    .is_some_and(|unit| unit.position() == observation.position)
            {
                let command = GameCommand::ReplaceLocalMovementPlan {
                    unit_id: id,
                    destination: *target,
                };
                self.record_work(WorkMetric::EncounterCommands, 1);
                policy.work.0.resupply_routes += 1;
                let result = self.apply_faction_command(FactionId::SideB, &command);
                if matches!(result, Ok(CommandResult::MovementPlanReplaced { .. })) {
                    encounter.commander.orders.insert(
                        id,
                        CommanderOrder {
                            target: *target,
                            issued_at: decision.tick,
                        },
                    );
                    if let Some(mode) = policy.units.get_mut(&id) {
                        mode.resupply_target = Some(*target);
                        mode.resupply_origin = Some(observation.position);
                    }
                }
                if let Some(mode) = policy.units.get_mut(&id) {
                    mode.resupply_attempts = mode.resupply_attempts.saturating_add(1);
                    mode.reconsider_at = decision
                        .tick
                        .value()
                        .saturating_add(LogisticsCommanderRules::COOLDOWN_TICKS);
                }
                decision
                    .commands
                    .push(CommanderCommandFeedback { command, result });
            } else if owned.is_some_and(|order| self.encounter_owned_order_active(id, order)) {
                let command = GameCommand::ClearMovementPlan { unit_id: id };
                self.record_work(WorkMetric::EncounterCommands, 1);
                let result = self.apply_faction_command(FactionId::SideB, &command);
                if matches!(
                    result,
                    Ok(CommandResult::MovementPlanCleared { .. }
                        | CommandResult::NoMovementPlan(_))
                ) {
                    encounter.commander.orders.remove(&id);
                }
                decision
                    .commands
                    .push(CommanderCommandFeedback { command, result });
            }
        }
    }
}

#[cfg(test)]
mod tests;
