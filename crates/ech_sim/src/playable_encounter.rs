//! A bounded recurring opponent using the existing destination/contact executor.
//! Observation is exact sandbox intelligence in seven objective-local cells;
//! routes, contacts, combat and capture remain ordinary faction commands.

use std::collections::BTreeMap;

use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

use crate::{
    CommandResult, DestinationIntentStatus, FactionId, FormationId, GameCommand, GameState,
    MovementProfile, OobStructuralPolicy, OrderOfBattleDefinition, SimTick, TerritorialControl,
    Unit, UnitId, UnitRole, WorkMetric,
};

mod logistics_policy;
pub use logistics_policy::*;

/// Version-one commander policy. Execution/route budgets remain the existing
/// destination engine's versioned policy; each command requests at most one route.
pub struct CommanderRules;
impl CommanderRules {
    pub const VERSION: u16 = 1;
    pub const CADENCE: u64 = 8;
    pub const MIN_RECONSIDERATION: u64 = 4;
    pub const STALL_TICKS: u64 = 32;
    pub const RETRY_TICKS: u64 = 24;
    pub const REGROUP_TICKS: u64 = 16;
    pub const MAX_ATTEMPTS: u8 = 3;
    pub const MAX_COMMANDS: usize = 3;
    pub const READINESS_PERCENT: u32 = 40;
    pub const STRONG_DEFENCE_BATTALIONS: usize = 4;
}

/// Versioned scenario rules, expressed only in authoritative simulation ticks.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EncounterRules {
    pub objective: MicroHexCoord,
    pub hold_ticks: u64,
    pub deadline_ticks: u64,
}

impl Default for EncounterRules {
    fn default() -> Self {
        Self {
            objective: MicroHexCoord::new(0, -3),
            hold_ticks: 16,
            deadline_ticks: 384,
        }
    }
}

/// Terminal result is sampled after ordinary movement/combat/recovery.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum EncounterOutcome {
    AttackerVictory { tick: SimTick },
    DefenderVictory { tick: SimTick },
}

/// These are command-selection intentions, never new combat or movement rules.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CommanderIntent {
    Prepare,
    Advance,
    CommitReserve,
    AlternateApproach,
    Regroup,
    Wait,
    HoldObjective,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum CommanderReason {
    OpeningPreparation,
    ObjectiveAvailable,
    DefenceReinforced,
    DefenceTooStrong,
    ApproachStalled,
    ReadinessInsufficient,
    RetryBackoff,
    RetryBudgetExhausted,
    Captured,
}

/// Passive retained observations. Enemy attributes enter only via the existing
/// faction-aware estimator at the objective and its six neighbours.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct CommanderObservation {
    pub ready_battalions: usize,
    pub committed_ready_battalions: usize,
    pub available_reserves: usize,
    pub friendly_attack_power: u32,
    pub known_defenders: usize,
    pub defence_power: u32,
    pub objective_controlled: bool,
    pub objective_combat: bool,
    pub friendly_positions: Vec<(UnitId, MicroHexCoord)>,
    pub failed_orders: usize,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CommanderCommandFeedback {
    pub command: GameCommand,
    pub result: Result<CommandResult, crate::CommandAuthorityRejection>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CommanderDecision {
    pub tick: SimTick,
    pub intent: CommanderIntent,
    pub reason: CommanderReason,
    pub observation: CommanderObservation,
    pub commands: Vec<CommanderCommandFeedback>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct CommanderOrder {
    target: MicroHexCoord,
    issued_at: SimTick,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct CommanderRetry {
    attempts: u8,
    retry_at: u64,
}

/// All inputs affecting future decisions survive clone/continuation and serde.
/// The bounded trace is for developer inspection; it grants no player authority.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EncounterCommander {
    pub policy_version: u16,
    pub participants: Vec<UnitId>,
    pub intent: CommanderIntent,
    pub decisions: Vec<CommanderDecision>,
    pub committed: usize,
    pub approach: usize,
    pub last_decision_tick: u64,
    pub last_progress_tick: u64,
    pub reconsider_at: u64,
    last_observation: Option<CommanderObservation>,
    orders: BTreeMap<UnitId, CommanderOrder>,
    retries: BTreeMap<UnitId, CommanderRetry>,
    /// Units released by another admitted producer cannot be silently reclaimed.
    released: Vec<UnitId>,
    approaches_tried: u8,
}

impl EncounterCommander {
    pub(crate) fn validate_saved_history(&self) -> Result<(), String> {
        let participants = self
            .participants
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        if participants.len() != self.participants.len()
            || self.committed > self.participants.len()
            || self.approach >= 3
            || self.approaches_tried > 3
            || self
                .orders
                .keys()
                .chain(self.retries.keys())
                .chain(&self.released)
                .any(|id| !participants.contains(id))
            || self
                .retries
                .values()
                .any(|r| r.attempts > CommanderRules::MAX_ATTEMPTS)
            || self
                .decisions
                .iter()
                .any(|decision| decision.commands.len() > CommanderRules::MAX_COMMANDS)
        {
            return Err("invalid encounter commander retained history".into());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct EncounterState {
    pub rules: EncounterRules,
    pub player_formation: FormationId,
    pub opponent_formation: FormationId,
    pub hold_started_at: Option<SimTick>,
    pub hold_progress: u64,
    pub outcome: Option<EncounterOutcome>,
    pub commander: EncounterCommander,
}

impl EncounterState {
    pub(crate) fn new(
        rules: EncounterRules,
        player_formation: FormationId,
        opponent_formation: FormationId,
        participants: Vec<UnitId>,
    ) -> Self {
        Self {
            rules,
            player_formation,
            opponent_formation,
            hold_started_at: None,
            hold_progress: 0,
            outcome: None,
            commander: EncounterCommander {
                policy_version: CommanderRules::VERSION,
                participants,
                intent: CommanderIntent::Prepare,
                decisions: Vec::new(),
                committed: 3,
                approach: 0,
                last_decision_tick: 0,
                last_progress_tick: 0,
                reconsider_at: 0,
                last_observation: None,
                orders: BTreeMap::new(),
                retries: BTreeMap::new(),
                released: Vec::new(),
                approaches_tried: 0,
            },
        }
    }

    #[must_use]
    pub const fn terminal(&self) -> bool {
        self.outcome.is_some()
    }
}

pub struct PlayableEncounter {
    pub state: GameState,
    pub player_formation: FormationId,
    pub focus: MicroHexCoord,
}

/// Explicit reproducible placement on the caller's unchanged V2 map. Both
/// sides use the existing standard three-Regiment/nine-Battalion builder.
pub fn build_playable_encounter(
    map: MicroHexMap,
    rules: EncounterRules,
) -> Result<PlayableEncounter, String> {
    if rules.hold_ticks == 0 || rules.deadline_ticks == 0 {
        return Err("Encounter hold and deadline must be positive simulation ticks".into());
    }
    if rules.objective != EncounterRules::default().objective {
        return Err("This encounter has one authored objective at (0,-3)".into());
    }
    let mut state = GameState::new(map);
    let coordinates = state
        .map()
        .iter()
        .map(|t| t.coordinate())
        .collect::<Vec<_>>();
    for coordinate in coordinates {
        state
            .set_control(
                coordinate,
                TerritorialControl::Controlled(if coordinate.q() <= 0 {
                    FactionId::SideA
                } else {
                    FactionId::SideB
                }),
            )
            .map_err(|error| format!("encounter control: {error:?}"))?;
    }
    let mut formations = Vec::new();
    for (faction, side, base, owner, positions, hq) in [
        (
            FactionId::SideA,
            "A",
            1000,
            110,
            [
                (0, -3),
                (-3, -4),
                (-3, -2),
                (-5, -5),
                (-5, -4),
                (-5, -3),
                (-5, -2),
                (-5, -1),
                (-5, 0),
            ],
            (-6, -3),
        ),
        (
            FactionId::SideB,
            "B",
            2000,
            210,
            [
                (4, -4),
                (4, -3),
                (4, -2),
                (5, -5),
                (5, -4),
                (5, -3),
                (6, -5),
                (6, -4),
                (6, -3),
            ],
            (7, -4),
        ),
    ] {
        crate::scenario::add_standard_division(
            &mut formations,
            faction,
            None,
            side,
            crate::scenario::StandardDivisionSpec {
                division: owner,
                regiments: [owner + 1, owner + 3, owner + 4],
                leaves: std::array::from_fn(|i| base * 10 + 1 + i as u32),
                battalions: std::array::from_fn(|i| base + 1 + i as u32),
                hq: base + 90,
                designation: "1st",
                display_order: 0,
            },
        );
        for (index, (q, r)) in positions.into_iter().chain([hq]).enumerate() {
            let role = if index == 9 {
                UnitRole::Headquarters
            } else {
                UnitRole::Battalion
            };
            let id = UnitId::new(if index == 9 {
                base + 90
            } else {
                base + 1 + index as u32
            });
            let coordinate = MicroHexCoord::new(q, r);
            if !state
                .map()
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
            {
                return Err(format!("Encounter requires traversable V2 cell ({q},{r})"));
            }
            state
                .insert_unit(Unit::new_with_role(
                    id,
                    faction,
                    format!("{side} encounter {id}"),
                    coordinate,
                    MovementProfile::ProvisionalGround,
                    role,
                ))
                .map_err(|error| format!("encounter unit: {error}"))?;
        }
    }
    state
        .install_order_of_battle(OrderOfBattleDefinition {
            policy: OobStructuralPolicy::provisional(),
            formations,
            operational_assignments: Vec::new(),
        })
        .map_err(|error| format!("encounter hierarchy: {error}"))?;
    let player_formation = FormationId::new(110);
    let opponent_formation = FormationId::new(210);
    let participants = state.effective_operational_manoeuvre_battalion_ids(opponent_formation);
    state.encounter = Some(EncounterState {
        rules,
        player_formation,
        opponent_formation,
        hold_started_at: None,
        hold_progress: 0,
        outcome: None,
        commander: EncounterCommander {
            policy_version: CommanderRules::VERSION,
            participants,
            intent: CommanderIntent::Prepare,
            decisions: Vec::new(),
            committed: 3,
            approach: 0,
            last_decision_tick: 0,
            last_progress_tick: 0,
            reconsider_at: 0,
            last_observation: None,
            orders: BTreeMap::new(),
            retries: BTreeMap::new(),
            released: Vec::new(),
            approaches_tried: 0,
        },
    });
    Ok(PlayableEncounter {
        state,
        player_formation,
        focus: rules.objective,
    })
}

impl GameState {
    pub(crate) fn encounter_commander_protects_unit(&self, id: UnitId) -> bool {
        self.playable_encounter().is_some_and(|encounter| {
            encounter.commander.participants.contains(&id)
                && !encounter.commander.released.contains(&id)
        })
    }

    /// Internal commander admission temporarily takes EncounterState out, so
    /// only a different admitted command producer releases these leases. This
    /// also distinguishes a same-tick/same-destination manual replacement.
    pub(crate) fn encounter_manual_result(&mut self, result: &CommandResult) {
        let ids = match result {
            CommandResult::FormationRelocation(crate::RelocationCommandResult::Accepted {
                plan_id,
            }) => self
                .relocation_plan(*plan_id)
                .map_or_else(Vec::new, |plan| {
                    plan.preview
                        .participants
                        .iter()
                        .map(|p| p.unit_id)
                        .collect()
                }),
            CommandResult::DestinationIntentSet { unit_id, .. }
            | CommandResult::DestinationIntentAppended { unit_id, .. }
            | CommandResult::MovementPlanReplaced { unit_id, .. }
            | CommandResult::MovementWaypointAppended { unit_id, .. }
            | CommandResult::MovementPlanCleared { unit_id, .. }
            | CommandResult::NoMovementPlan(unit_id) => vec![*unit_id],
            CommandResult::GroupAreaAdvance(result) | CommandResult::GroupAreaMove(result) => {
                result
                    .assigned
                    .iter()
                    .map(|assignment| assignment.unit_id)
                    .collect()
            }
            CommandResult::AttackOrder(result) => result
                .accepted_active
                .iter()
                .chain(&result.accepted_reserve)
                .copied()
                .collect(),
            _ => Vec::new(),
        };
        let Some(encounter) = self.encounter.as_mut() else {
            return;
        };
        for id in ids {
            if encounter.commander.participants.contains(&id) {
                encounter.commander.orders.remove(&id);
                if let Some(policy) = self.logistics_commander.as_mut()
                    && let Some(unit) = policy.units.get_mut(&id)
                {
                    unit.resupply_target = None;
                    unit.resupply_origin = None;
                }
                if !encounter.commander.released.contains(&id) {
                    encounter.commander.released.push(id);
                }
            }
        }
    }

    #[must_use]
    pub fn playable_encounter(&self) -> Option<&EncounterState> {
        self.encounter.as_ref()
    }

    /// Seven indexed local occupancy/estimator reads and the fixed nine-unit
    /// participant snapshot. No route searches or hierarchy reconstruction.
    fn observe_encounter(&self, encounter: &EncounterState) -> CommanderObservation {
        self.record_work(WorkMetric::EncounterObservations, 1);
        let mut observation = CommanderObservation::default();
        let objective = encounter.rules.objective;
        let neighbours = objective.checked_neighbours().unwrap_or([objective; 6]);
        for cell in std::iter::once(objective).chain(neighbours) {
            let estimate = self.estimate_enemy_strength(FactionId::SideB, cell);
            observation.known_defenders += estimate.known_defenders;
            observation.defence_power = observation
                .defence_power
                .saturating_add(estimate.defence_power);
        }
        observation.objective_controlled = self.encounter_objective_held(objective);
        observation.objective_combat = self.active_combat_at(objective).is_some();
        observation.friendly_attack_power = self
            .estimate_friendly_attack(&encounter.commander.participants, objective)
            .attack_power;
        for (index, id) in encounter.commander.participants.iter().enumerate() {
            if let Some(unit) = self.unit(*id) {
                observation.friendly_positions.push((*id, unit.position()));
                if commander_ready(unit) {
                    observation.ready_battalions += 1;
                    if index < encounter.commander.committed {
                        observation.committed_ready_battalions += 1;
                    } else if self.engagement_for_unit(*id).is_none() {
                        observation.available_reserves += 1;
                    }
                }
                if self.destination_intent(*id).is_some_and(|intent| {
                    matches!(intent.status(), DestinationIntentStatus::Failed { .. })
                }) {
                    observation.failed_orders += 1;
                }
            }
        }
        observation
    }

    fn encounter_objective_held(&self, objective: MicroHexCoord) -> bool {
        self.observe_objective_cell(FactionId::SideB, objective)
            .is_held()
    }

    /// Earliest reconsideration is four ticks; otherwise an eight-tick cadence.
    /// Preparation, retry and minimum approach commitments are retained authority.
    pub(crate) fn process_encounter_commander(&mut self) -> Vec<UnitId> {
        let Some(mut encounter) = self.encounter.take() else {
            return Vec::new();
        };
        let tick = self.clock().elapsed().value();
        if encounter.terminal()
            || (encounter.commander.last_observation.is_some()
                && tick
                    < encounter
                        .commander
                        .last_decision_tick
                        .saturating_add(CommanderRules::MIN_RECONSIDERATION))
        {
            self.encounter = Some(encounter);
            return Vec::new();
        }
        let started = self
            .logistics_commander
            .as_ref()
            .map(|_| std::time::Instant::now());
        let nodes_before = self
            .logistics_commander
            .as_ref()
            .map_or(0, |_| self.work_diagnostics().movement_nodes_visited);
        let mut logistics = self.logistics_commander.take();
        let supply_changed = logistics
            .as_mut()
            .is_some_and(|policy| self.refresh_logistics_modes(&mut encounter, policy, tick));
        let observation = self.observe_encounter(&encounter);
        let commander = &mut encounter.commander;
        let changed = supply_changed || commander.last_observation.as_ref() != Some(&observation);
        if !changed
            && tick
                < commander
                    .last_decision_tick
                    .saturating_add(CommanderRules::CADENCE)
        {
            self.logistics_commander = logistics;
            self.encounter = Some(encounter);
            return Vec::new();
        }
        if commander.last_observation.as_ref().is_none_or(|last| {
            last.friendly_positions != observation.friendly_positions
                || last.objective_controlled != observation.objective_controlled
        }) {
            commander.last_progress_tick = tick;
        }
        let stalled = tick.saturating_sub(commander.last_progress_tick);
        let (intent, reason) = if commander.last_observation.is_none() {
            (
                CommanderIntent::Prepare,
                CommanderReason::OpeningPreparation,
            )
        } else if observation.objective_controlled {
            (CommanderIntent::HoldObjective, CommanderReason::Captured)
        } else if logistics.as_ref().is_some_and(|policy| {
            !policy
                .units
                .values()
                .any(|unit| unit.mode == LogisticsUnitMode::Ready)
        }) {
            (CommanderIntent::Wait, CommanderReason::RetryBackoff)
        } else if observation.known_defenders >= CommanderRules::STRONG_DEFENCE_BATTALIONS
            && observation.defence_power > observation.friendly_attack_power
        {
            // A strong observed local defence outranks another reserve wave.
            // Actual adjacent attack slots/axes come from the combat estimator;
            // distant reserves are not counted as immediate fighting power.
            commander.reconsider_at = tick.saturating_add(CommanderRules::REGROUP_TICKS);
            (CommanderIntent::Regroup, CommanderReason::DefenceTooStrong)
        } else if logistics.as_ref().is_some_and(|policy| {
            let effective =
                self.effective_operational_manoeuvre_battalion_ids(encounter.opponent_formation);
            commander.committed < 6
                && observation.committed_ready_battalions * 2 < commander.committed
                && commander
                    .participants
                    .iter()
                    .skip(commander.committed)
                    .filter(|id| {
                        effective.contains(id)
                            && policy.can_commit(**id)
                            && self.unit(**id).is_some_and(commander_ready)
                            && self.logistics_unit_available(
                                encounter.rules.objective,
                                commander,
                                **id,
                            )
                    })
                    .take(3)
                    .count()
                    == 3
        }) {
            // A recovered reserve wave uses the same bounded commitment/executor;
            // routed or failed-contact participants are never silently reactivated.
            commander.committed = 6;
            (
                CommanderIntent::CommitReserve,
                CommanderReason::DefenceReinforced,
            )
        } else if observation.committed_ready_battalions * 2 < commander.committed {
            commander.reconsider_at = tick.saturating_add(CommanderRules::REGROUP_TICKS);
            (
                CommanderIntent::Regroup,
                CommanderReason::ReadinessInsufficient,
            )
        } else if tick < commander.reconsider_at {
            (CommanderIntent::Wait, CommanderReason::RetryBackoff)
        } else if commander.approaches_tried >= CommanderRules::MAX_ATTEMPTS {
            (CommanderIntent::Wait, CommanderReason::RetryBudgetExhausted)
        } else if observation.available_reserves >= 3
            && commander.committed < 6
            && (observation.known_defenders >= 2
                || (observation.friendly_attack_power > 0
                    && observation.defence_power > observation.friendly_attack_power))
        {
            commander.committed = 6;
            (
                CommanderIntent::CommitReserve,
                CommanderReason::DefenceReinforced,
            )
        } else if stalled >= CommanderRules::STALL_TICKS && !observation.objective_combat {
            commander.approach = (commander.approach + 1) % 3;
            commander.approaches_tried = commander.approaches_tried.saturating_add(1);
            commander.last_progress_tick = tick;
            commander.reconsider_at = tick.saturating_add(CommanderRules::CADENCE);
            (
                CommanderIntent::AlternateApproach,
                CommanderReason::ApproachStalled,
            )
        } else {
            (
                CommanderIntent::Advance,
                CommanderReason::ObjectiveAvailable,
            )
        };
        commander.intent = intent;
        commander.last_decision_tick = tick;
        commander.last_observation = Some(observation.clone());
        self.record_work(WorkMetric::EncounterDecisions, 1);
        let mut decision = CommanderDecision {
            tick: SimTick::new(tick),
            intent,
            reason,
            observation,
            commands: Vec::new(),
        };
        if let Some(policy) = logistics.as_mut() {
            self.manage_logistics_recovery(&mut encounter, &mut decision, policy);
        }
        match intent {
            CommanderIntent::Advance
            | CommanderIntent::CommitReserve
            | CommanderIntent::AlternateApproach => {
                self.advance_encounter_force(&mut encounter, &mut decision, logistics.as_ref());
            }
            CommanderIntent::Regroup | CommanderIntent::HoldObjective => {
                self.stop_encounter_commitment(&mut encounter, &mut decision, logistics.as_ref());
            }
            CommanderIntent::Prepare | CommanderIntent::Wait => {}
        }
        // Retain a bounded last-128 decision log even for a very long deadline.
        if encounter.commander.decisions.len() == 128 {
            encounter.commander.decisions.remove(0);
        }
        let changed = decision
            .commands
            .iter()
            .filter_map(|feedback| match feedback.result {
                Ok(
                    CommandResult::DestinationIntentSet { unit_id, .. }
                    | CommandResult::MovementPlanCleared { unit_id, .. }
                    | CommandResult::MovementPlanReplaced { unit_id, .. },
                ) => Some(unit_id),
                _ => None,
            })
            .collect();
        encounter.commander.decisions.push(decision);
        if let Some(policy) = logistics.as_mut() {
            policy.finish_decision(
                &encounter,
                tick,
                self.work_diagnostics()
                    .movement_nodes_visited
                    .saturating_sub(nodes_before),
                started.map_or(0, |started| {
                    started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64
                }),
            );
        }
        self.logistics_commander = logistics;
        self.encounter = Some(encounter);
        changed
    }

    fn advance_encounter_force(
        &mut self,
        encounter: &mut EncounterState,
        decision: &mut CommanderDecision,
        logistics: Option<&LogisticsCommanderState>,
    ) {
        let objective = encounter.rules.objective;
        // The same three local approach offsets are interpreted against the
        // authored encounter point. The original V2 point yields its exact
        // existing cells; scenario configuration never changes commander policy.
        let Some(approaches) = encounter_approaches(objective) else {
            return;
        };
        self.record_work(WorkMetric::EncounterCandidates, 3);
        let effective =
            self.effective_operational_manoeuvre_battalion_ids(encounter.opponent_formation);
        let commander = &mut encounter.commander;
        // Reserve expansion remains the existing explicit commander decision;
        // logistics ranks the authorised pool without consuming later reserves.
        let mut candidates = commander
            .participants
            .iter()
            .copied()
            .take(commander.committed)
            .collect::<Vec<_>>();
        if let Some(policy) = logistics {
            candidates.retain(|id| {
                effective.contains(id)
                    && self.unit(*id).is_some_and(commander_ready)
                    && policy.can_commit(*id)
                    && self.logistics_unit_available(encounter.rules.objective, commander, *id)
            });
            candidates.sort_by_key(|id| {
                (
                    !commander
                        .orders
                        .get(id)
                        .is_some_and(|order| self.encounter_owned_order_active(*id, order)),
                    std::cmp::Reverse(policy.observations.get(id).map_or(0, |o| o.stock)),
                    *id,
                )
            });
        }
        let commitment_slots = if logistics.is_some() {
            commander.committed.saturating_sub(
                commander
                    .participants
                    .iter()
                    .take(commander.committed)
                    .filter(|id| {
                        effective.contains(id)
                            && !commander.released.contains(id)
                            && self.engagement_for_unit(**id).is_some()
                    })
                    .count(),
            )
        } else {
            commander.committed
        };
        for (index, id) in candidates.into_iter().take(commitment_slots).enumerate() {
            if decision.commands.len() >= CommanderRules::MAX_COMMANDS {
                break;
            }
            if commander.released.contains(&id) || !effective.contains(&id) {
                continue;
            }
            let Some(unit) = self.unit(id) else {
                continue;
            };
            if !commander_ready(unit) || self.engagement_for_unit(id).is_some() {
                continue;
            }
            if unit.position() == objective {
                continue;
            }
            let owned = commander.orders.get(&id);
            let current = self.destination_intent(id);
            // Existing orders from another producer are never imported as AI ownership.
            if current.is_some_and(|intent| intent.status().is_active())
                && !owned.is_some_and(|order| {
                    current.is_some_and(|intent| {
                        intent.issued_at() == order.issued_at
                            && intent.ultimate_destination() == Some(order.target)
                    })
                })
            {
                commander.released.push(id);
                continue;
            }
            // Stock ranking chooses new recipients, never their approach axis.
            // Existing participants retain a stable lane when rationing changes.
            let lane = if logistics.is_some() {
                commander
                    .participants
                    .iter()
                    .position(|candidate| *candidate == id)
                    .unwrap_or(index)
            } else {
                index
            };
            let Some(stage) = approaches
                .get((lane + commander.approach) % approaches.len())
                .copied()
            else {
                continue;
            };
            let target = if unit.position().distance_to(objective) <= 1 {
                objective
            } else {
                stage
            };
            if owned.is_some_and(|order| order.target == target)
                && current.is_some_and(|intent| intent.status().is_active())
            {
                self.record_work(WorkMetric::EncounterRetainedOrders, 1);
                continue;
            }
            if commander.retries.get(&id).is_some_and(|retry| {
                retry.attempts >= CommanderRules::MAX_ATTEMPTS
                    || decision.tick.value() < retry.retry_at
            }) {
                continue;
            }
            if !self
                .map()
                .get(target)
                .is_some_and(|tile| tile.is_traversable())
            {
                continue;
            }
            let attempts = commander.retries.get(&id).map_or(0, |retry| retry.attempts);
            let command = GameCommand::IssueAdvanceTo {
                unit_id: id,
                destination: target,
                append: false,
            };
            self.record_work(WorkMetric::EncounterCommands, 1);
            let result = self.apply_faction_command(FactionId::SideB, &command);
            let accepted = matches!(result, Ok(CommandResult::DestinationIntentSet { .. }));
            if accepted {
                commander.orders.insert(
                    id,
                    CommanderOrder {
                        target,
                        issued_at: decision.tick,
                    },
                );
            }
            commander.retries.insert(
                id,
                CommanderRetry {
                    attempts: attempts.saturating_add(1),
                    retry_at: decision.tick.value().saturating_add(if accepted {
                        CommanderRules::CADENCE
                    } else {
                        CommanderRules::RETRY_TICKS
                    }),
                },
            );
            decision
                .commands
                .push(CommanderCommandFeedback { command, result });
        }
    }

    /// Clear only still-owned orders using existing cancellation semantics. No
    /// withdrawal, recovery, position or combat-result manipulation is introduced.
    fn stop_encounter_commitment(
        &mut self,
        encounter: &mut EncounterState,
        decision: &mut CommanderDecision,
        logistics: Option<&LogisticsCommanderState>,
    ) {
        let effective = logistics.map(|_| {
            self.effective_operational_manoeuvre_battalion_ids(encounter.opponent_formation)
        });
        let ids = encounter
            .commander
            .orders
            .keys()
            .copied()
            .collect::<Vec<_>>();
        for id in ids {
            if decision.commands.len() >= CommanderRules::MAX_COMMANDS {
                break;
            }
            // An ongoing ordinary combat retains its own resolution. Clearing a
            // direct destination is not a new combat-withdrawal permission.
            if self.engagement_for_unit(id).is_some() {
                continue;
            }
            if logistics.is_some()
                && (effective
                    .as_ref()
                    .is_none_or(|members| !members.contains(&id))
                    || !self.logistics_unit_available(
                        encounter.rules.objective,
                        &encounter.commander,
                        id,
                    ))
            {
                continue;
            }
            if logistics.is_some_and(|policy| {
                policy.units.get(&id).is_some_and(|unit| {
                    unit.mode == LogisticsUnitMode::Recovering && unit.resupply_target.is_some()
                })
            }) {
                continue;
            }
            let Some(order) = encounter.commander.orders.get(&id) else {
                continue;
            };
            if !self.encounter_owned_order_active(id, order) {
                continue;
            }
            let command = GameCommand::ClearMovementPlan { unit_id: id };
            self.record_work(WorkMetric::EncounterCommands, 1);
            let result = self.apply_faction_command(FactionId::SideB, &command);
            if matches!(
                result,
                Ok(CommandResult::MovementPlanCleared { .. } | CommandResult::NoMovementPlan(_))
            ) {
                encounter.commander.orders.remove(&id);
            }
            decision
                .commands
                .push(CommanderCommandFeedback { command, result });
        }
    }

    pub(crate) fn resolve_encounter_objective(&mut self) {
        let Some(mut encounter) = self.encounter.take() else {
            return;
        };
        let tick = self.clock().elapsed();
        if self.encounter_objective_held(encounter.rules.objective) {
            let started = *encounter.hold_started_at.get_or_insert(tick);
            encounter.hold_progress = tick.value().saturating_sub(started.value());
        } else {
            encounter.hold_started_at = None;
            encounter.hold_progress = 0;
        }
        // Success wins an exact same-tick tie with the deadline. A newly captured
        // objective starts at zero full intervals; contested occupancy resets it.
        if encounter.hold_progress >= encounter.rules.hold_ticks {
            encounter.outcome = Some(EncounterOutcome::AttackerVictory { tick });
        } else if tick.value() >= encounter.rules.deadline_ticks {
            encounter.outcome = Some(EncounterOutcome::DefenderVictory { tick });
        }
        self.encounter = Some(encounter);
    }
}

pub(crate) fn encounter_approaches(objective: MicroHexCoord) -> Option<[MicroHexCoord; 3]> {
    Some([
        MicroHexCoord::new(objective.q().checked_add(1)?, objective.r().checked_sub(1)?),
        MicroHexCoord::new(objective.q().checked_add(1)?, objective.r()),
        MicroHexCoord::new(objective.q(), objective.r().checked_add(1)?),
    ])
}

fn commander_ready(unit: &Unit) -> bool {
    unit.faction() == FactionId::SideB
        && unit.can_capture_territory()
        && u32::from(unit.organisation().value()) * 100
            >= u32::from(unit.maximum_organisation().value()) * CommanderRules::READINESS_PERCENT
}

#[cfg(test)]
mod tests;
