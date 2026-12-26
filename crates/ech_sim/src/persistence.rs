//! Versioned host simulation persistence. These records contain full authority,
//! including both factions, and must never be used as fog-filtered client packets.
use std::{error::Error, fmt};

use bincode::Options;
use ech_core::{MicroHexCoord, MicroHexMap};
use serde::{Deserialize, Serialize};

use crate::{
    FactionId, FormationId, FrontLineOrderId, GameState, OrderOfBattleDefinition, SimTick,
};

/// Hard file/decode budget. The fixed schema has no recursive record types.
pub const MAX_SAVE_BYTES: usize = 64 * 1024 * 1024;
pub const SAVE_FORMAT_VERSION: u32 = 1;
/// River-bound envelope. The legacy river-off encoding remains version one.
pub const RIVER_SAVE_FORMAT_VERSION: u32 = 2;
/// Supply-bound envelope. Supply-off saves retain their exact v1/v2 encoding.
pub const SUPPLY_SAVE_FORMAT_VERSION: u32 = 3;
/// Opt-in logistics commander envelope. Existing v1-v3 payloads are unchanged.
pub const LOGISTICS_SAVE_FORMAT_VERSION: u32 = 4;
/// Temporary battle-group authority. Pristine sessions retain their v1-v4 bytes.
pub const BATTLE_GROUP_SAVE_FORMAT_VERSION: u32 = 5;
/// Opt-in typed staffing and named command authority; legacy payloads are unchanged.
pub const PERSONNEL_SAVE_FORMAT_VERSION: u32 = 6;
/// Explicit national ownership and resources. Earlier envelopes retain their wire layouts.
pub const COUNTRY_SAVE_FORMAT_VERSION: u32 = 7;
/// Explicit independence, participation generations and deferred handoffs.
pub const HANDOFF_SAVE_FORMAT_VERSION: u32 = 8;
/// Optional controller authority, evidence and pending work. v1–8 imply Manual.
pub const INTELLIGENCE_SAVE_FORMAT_VERSION: u32 = 9;
/// Optional national production, including all handoff and intelligence authority.
pub const PRODUCTION_SAVE_FORMAT_VERSION: u32 = 10;
/// Free Play with an explicit national controller. Manual games still use V10.
pub const OPPONENT_SAVE_FORMAT_VERSION: u32 = 11;
/// Optional independent frontage and recovery authority.
pub const FRONTAGE_MISSION_SAVE_FORMAT_VERSION: u32 = 12;
/// Optional relative-power doctrine. Unconfigured sessions retain the previous wire layout.
pub const FORCE_POLICY_SAVE_FORMAT_VERSION: u32 = 13;
/// Reviewed tactical command scope. Older payloads retain their original layout.
pub const TACTICAL_ADVANCE_SAVE_FORMAT_VERSION: u32 = 14;
/// Non-empty player order ownership, retained across movement completion.
pub const PLAYER_ORDER_SAVE_FORMAT_VERSION: u32 = 15;
/// Strategic transport rules, countdowns, retained queued routes and holds.
pub const REDEPLOYMENT_SAVE_FORMAT_VERSION: u32 = 16;
/// V1 immutable capability catalogue, mixed pace, command retention and HQ returns.
pub const BATTALION_SAVE_FORMAT_VERSION: u32 = 17;
/// Physical artillery, policy, live support, finite stores and geographic binding.
pub const ARTILLERY_SAVE_FORMAT_VERSION: u32 = 18;
/// V2 specialists share the material ledger and add retained ground support reports.
pub const COMBAT_SUPPORT_SAVE_FORMAT_VERSION: u32 = 19;
/// Adds a country library and explicit indirect targets around the applicable
/// V1..V19 payload. Both are optional, even in a legacy scenario.
pub const FORMATION_DESIGNER_SAVE_FORMAT_VERSION: u32 = 20;
/// Optional, single V21 wrapper over the original map and roster format.
pub const EQUIPMENT_SAVE_FORMAT_VERSION: u32 = 21;
const EQUIPMENT_RULES: u32 = 1;
type EquipmentEnvelope = (
    u32,
    u32,
    Vec<u8>,
    crate::EquipmentState,
    crate::EquipmentIndustry,
    crate::state::allocation::EquipmentDistribution,
);

type DesignEnvelope = (
    u32,
    u32,
    Vec<u8>,
    crate::TemplateLibrary,
    std::collections::BTreeMap<crate::UnitId, crate::CombatId>,
);
const SUPPORT_RULES_VERSION: u16 = 1;
const ARTILLERY_RULES_VERSION: u16 = 1;
const CATALOGUE_VERSION: u16 = 1;
const MAGIC: &[u8; 8] = b"ECHSAVE1";
const HEADER_BYTES: usize = 8 + 4 + 8 + 32;

/// Presentation configuration for the objective demonstration, separate from its
/// authoritative objective records. Unconfirmed player drafts are never saved.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SavedObjectiveDemo {
    pub player_formation: FormationId,
    pub player_source: FrontLineOrderId,
    pub focus: MicroHexCoord,
    pub hold_target: MicroHexCoord,
    pub capture_target: MicroHexCoord,
}

/// Stable scenario and immutable-content identity, never absolute path identity.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SaveMetadata {
    pub name: String,
    pub scenario: String,
    pub map_fingerprint: String,
    pub content_fingerprint: String,
    pub player_faction: Option<FactionId>,
    pub objective_demo: Option<SavedObjectiveDemo>,
}

impl SaveMetadata {
    fn validate_player(&self, snapshot: &FrozenSimulation) -> Result<(), SaveError> {
        if let Some(policy) = snapshot.state.opponent()
            && (self.scenario != crate::FREE_PLAY_SCENARIO_ID
                || self.player_faction != Some(policy.faction.opposite())
                || self.objective_demo.is_some())
        {
            return Err(SaveError::InvalidState(
                "invalid opponent scenario or player".into(),
            ));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), SaveError> {
        if self.name.trim().is_empty()
            || self.name.len() > 80
            || self.name.chars().any(char::is_control)
            || self.scenario.is_empty()
            || self.scenario.len() > 80
            || !self
                .scenario
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            || !valid_digest(&self.map_fingerprint)
            || !valid_digest(&self.content_fingerprint)
        {
            return Err(SaveError::InvalidState("invalid save metadata".into()));
        }
        Ok(())
    }
}

/// Owned consistent snapshot taken at a complete command-admission/tick boundary.
/// Immutable map data, dense OOB caches and direct indexes are excluded. All
/// pending work, continuation seeds, leases, histories and decision inputs remain.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FrozenSimulation {
    pub(crate) state: GameState,
    pub(crate) oob: OrderOfBattleDefinition,
    map_fingerprint: String,
    #[serde(skip)]
    artillery_geography: Option<[u8; 32]>,
    #[serde(skip)]
    river_binding: Option<RiverSaveBinding>,
    #[serde(skip)]
    supply_binding: Option<crate::SupplyState>,
    #[serde(skip)]
    logistics_binding: Option<crate::LogisticsCommanderState>,
    #[serde(skip)]
    battle_group_binding: Option<crate::BattleGroups>,
    #[serde(skip)]
    personnel_binding: Option<PersonnelSaveBinding>,
    #[serde(skip)]
    country_binding: Option<CountrySaveBinding>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct PersonnelSaveBinding<T = crate::personnel::LegacyPersonnelState> {
    personnel: T,
    command: crate::CommandPersonnelState,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct CountrySaveBinding {
    registry: crate::countries::CountryRegistry,
    personnel: Option<PersonnelSaveBinding<crate::PersonnelState>>,
}

// Box the decoded snapshot so nested envelopes do not multiply full
// simulation temporaries on the caller's stack. Serde serializes a Box exactly
// as its pointee, preserving every historical byte layout and canonical check.
type HandoffSavePayload = (
    SaveMetadata,
    Box<FrozenSimulation>,
    Option<RiverSaveBinding>,
    Option<crate::SupplyState>,
    Option<crate::LogisticsCommanderState>,
    Option<crate::BattleGroups>,
    Option<PersonnelSaveBinding>,
    Option<CountrySaveBinding>,
    crate::handoff::Handoffs,
);

type CountrySavePayload = (
    SaveMetadata,
    Box<FrozenSimulation>,
    Option<RiverSaveBinding>,
    Option<crate::SupplyState>,
    Option<crate::LogisticsCommanderState>,
    Option<crate::BattleGroups>,
    CountrySaveBinding,
);

type ProductionSavePayload = (
    HandoffSavePayload,
    crate::state::intelligence::Intelligence,
    crate::production::Production,
);

type ArtillerySavePayload = (
    FrontageMissionSavePayload,
    crate::state::intelligence::ForcePolicyState,
    std::collections::BTreeMap<FrontLineOrderId, crate::state::TacticalAdvanceScope>,
    std::collections::BTreeSet<crate::UnitId>,
    crate::state::redeployment::Transport,
    u16,
    crate::state::CommandLifecycle,
    u16,
    [u8; 32],
    crate::state::artillery::ArtilleryState,
);

type SupportSavePayload = (
    ArtillerySavePayload,
    u16,
    std::collections::BTreeMap<crate::CombatId, crate::CombatSupportReport>,
);
type FrontageMissionSavePayload = (
    ProductionSavePayload,
    Option<crate::Opponent>,
    crate::containment::FrontageMissions,
    crate::state::operation_recovery::OffensiveRecoveryState,
);

type PersonnelSavePayload = (
    SaveMetadata,
    Box<FrozenSimulation>,
    Option<RiverSaveBinding>,
    Option<crate::SupplyState>,
    Option<crate::LogisticsCommanderState>,
    Option<crate::BattleGroups>,
    PersonnelSaveBinding,
);

#[cfg(test)]
mod personnel_tests;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct RiverSaveBinding {
    fingerprint: String,
    rules: crate::RiverCrossingRules,
}

impl FrozenSimulation {
    pub fn capture(state: &GameState) -> Result<Self, SaveError> {
        state.validate_persistence()?;
        // Count the authority encoding without allocating a buffer before any
        // snapshot copy. A small reserved margin covers metadata/header/digests.
        if codec()
            .serialized_size(&(
                state,
                state.oob().definition(),
                state.supply_state(),
                &state.logistics_commander,
                &state.battle_groups,
                &state.personnel,
                &state.command_personnel,
                &state.countries,
                &state.handoffs,
                &state.intelligence,
                &state.production,
                &state.opponent,
                &state.frontage_missions,
                &state.offensive_recovery,
                &state.force_policy,
                (
                    &state.tactical_advance_scopes,
                    &state.player_orders,
                    &state.transport,
                    &state.lifecycle,
                    &state.artillery,
                    &state.artillery.local,
                    &state.templates,
                    &state.artillery.targets,
                    &state.equipment,
                    &state.equipment_industry,
                    &state.equipment_distribution,
                ),
            ))
            .map_err(codec_error)?
            > MAX_SAVE_BYTES.saturating_sub(2048) as u64
        {
            return Err(SaveError::TooLarge);
        }
        Ok(Self {
            state: state.freeze_persistence_state(),
            oob: state.oob().definition().clone(),
            map_fingerprint: map_fingerprint(state.map()),
            artillery_geography: state
                .has_artillery()
                .then(|| artillery_geography(state.map())),
            river_binding: state
                .river_crossings()
                .rules()
                .map(|rules| RiverSaveBinding {
                    fingerprint: state.river_crossings().fingerprint().to_owned(),
                    rules,
                }),
            supply_binding: state.supply_config().map(|_| state.supply_state().clone()),
            logistics_binding: state.logistics_commander.clone(),
            battle_group_binding: (!state.battle_groups.is_pristine())
                .then(|| state.battle_groups.clone()),
            country_binding: state.countries.explicit.then(|| CountrySaveBinding {
                registry: state.countries.clone(),
                personnel: state.personnel.enabled().then(|| PersonnelSaveBinding {
                    personnel: state.personnel.clone(),
                    command: state.command_personnel.clone(),
                }),
            }),
            personnel_binding: if state.personnel.enabled() && !state.countries.explicit {
                Some(PersonnelSaveBinding {
                    personnel: crate::personnel::LegacyPersonnelState::from_current(
                        &state.personnel,
                    )
                    .map_err(SaveError::InvalidState)?,
                    command: state.command_personnel.clone(),
                })
            } else {
                None
            },
        })
    }

    /// Restores isolated state without issuing commands, advancing time, opening
    /// scenario orders, projection, pathfinding or planner execution.
    pub fn restore(mut self, map: MicroHexMap) -> Result<GameState, SaveError> {
        if self.supply_binding.is_some() {
            return Err(SaveError::SupplyMismatch);
        }
        if self.river_binding.is_some() {
            return Err(SaveError::RiverMismatch);
        }
        self.state.river_crossings = Default::default();
        self.restore_environment(map)
    }

    /// Requires the original exact immutable river index and versioned tuning.
    /// An unbound legacy save cannot silently acquire river mechanics.
    pub fn restore_with_rivers(
        mut self,
        map: MicroHexMap,
        crossings: crate::RiverCrossings,
    ) -> Result<GameState, SaveError> {
        if self.supply_binding.is_some() {
            return Err(SaveError::SupplyMismatch);
        }
        let Some(binding) = &self.river_binding else {
            return Err(SaveError::RiverMismatch);
        };
        if binding.fingerprint != crossings.fingerprint()
            || Some(binding.rules) != crossings.rules()
        {
            return Err(SaveError::RiverMismatch);
        }
        crossings
            .validate_map(&map)
            .map_err(|_| SaveError::RiverMismatch)?;
        self.state.river_crossings = crossings;
        self.restore_environment(map)
    }

    /// Restores a supply save only into the original authored configuration and
    /// immutable river environment. Restoring never consumes demand or delivers
    /// supply, and an old supply-off save cannot acquire stock on load.
    pub fn restore_with_supply_environment(
        self,
        map: MicroHexMap,
        crossings: crate::RiverCrossings,
        config: crate::SupplyConfig,
    ) -> Result<GameState, SaveError> {
        if self.logistics_binding.is_some() {
            return Err(SaveError::LogisticsMismatch);
        }
        self.restore_supply_environment(map, crossings, config)
    }

    /// Requires the separately opted-in commander and the original supply/river
    /// environment. Loading retains completed observations and decision timers.
    pub fn restore_with_logistics_environment(
        self,
        map: MicroHexMap,
        crossings: crate::RiverCrossings,
        config: crate::SupplyConfig,
    ) -> Result<GameState, SaveError> {
        if self.logistics_binding.is_none() {
            return Err(SaveError::LogisticsMismatch);
        }
        self.restore_supply_environment(map, crossings, config)
    }

    fn restore_supply_environment(
        mut self,
        map: MicroHexMap,
        crossings: crate::RiverCrossings,
        config: crate::SupplyConfig,
    ) -> Result<GameState, SaveError> {
        let Some(supply) = &self.supply_binding else {
            return Err(SaveError::SupplyMismatch);
        };
        if supply.config() != Some(&config) {
            return Err(SaveError::SupplyMismatch);
        }
        match &self.river_binding {
            Some(binding)
                if binding.fingerprint == crossings.fingerprint()
                    && Some(binding.rules) == crossings.rules() => {}
            None if !crossings.enabled() => {}
            _ => return Err(SaveError::RiverMismatch),
        }
        crossings
            .validate_map(&map)
            .map_err(|_| SaveError::RiverMismatch)?;
        self.state.river_crossings = crossings;
        self.restore_environment(map)
    }

    fn restore_environment(mut self, map: MicroHexMap) -> Result<GameState, SaveError> {
        if map_fingerprint(&map) != self.map_fingerprint {
            return Err(SaveError::MapMismatch);
        }
        self.validate()?;
        if self
            .artillery_geography
            .is_some_and(|key| key != artillery_geography(&map))
        {
            return Err(SaveError::MapMismatch);
        }
        let national_personnel = self.country_binding.take().and_then(|binding| {
            self.state.countries = binding.registry;
            binding.personnel
        });
        self.state.restore_persistence_indexes(map, self.oob)?;
        if self.state.equipment_enabled() {
            self.state
                .restore_equipment()
                .map_err(SaveError::InvalidState)?;
        }
        if let Some(mut groups) = self.battle_group_binding {
            groups.rebuild_indexes();
            self.state.battle_groups = groups;
        }
        if let Some(supply) = self.supply_binding {
            self.state
                .restore_supply(supply)
                .map_err(SaveError::InvalidState)?;
        }
        if let Some(logistics) = self.logistics_binding {
            self.state
                .restore_logistics_commander(logistics)
                .map_err(SaveError::InvalidState)?;
        }
        let personnel = if let Some(legacy) = self.personnel_binding {
            Some(PersonnelSaveBinding {
                personnel: legacy
                    .personnel
                    .into_current()
                    .map_err(SaveError::InvalidState)?,
                command: legacy.command,
            })
        } else {
            national_personnel
        };
        if let Some(binding) = personnel {
            self.state
                .restore_personnel(binding.personnel)
                .map_err(SaveError::InvalidState)?;
            self.state
                .restore_named_commanders(binding.command)
                .map_err(SaveError::InvalidState)?;
        }
        self.state
            .restore_artillery_indexes()
            .map_err(SaveError::InvalidState)?;
        self.state.validate_persistence()?;
        self.state.reset_intelligence_diagnostics();
        self.state.refresh_strength();
        Ok(self.state)
    }

    /// Validates map-independent bounds and structural relationships. Restore
    /// additionally validates immutable-map presence, occupancy and ownership.
    pub fn validate(&self) -> Result<(), SaveError> {
        self.state
            .templates
            .validate(|owner| {
                self.country_binding.as_ref().map_or_else(
                    || {
                        [crate::FactionId::SideA, crate::FactionId::SideB]
                            .into_iter()
                            .any(|side| owner == crate::CountryId::legacy(side))
                    },
                    |b| b.registry.entries.contains_key(&owner),
                )
            })
            .map_err(|e| SaveError::InvalidState(e.to_string()))?;
        if self.state.equipment_enabled() {
            let registry = &self
                .country_binding
                .as_ref()
                .ok_or_else(|| SaveError::InvalidState("Equipment without country owners".into()))?
                .registry;
            self.state
                .validate_equipment_for(registry)
                .map_err(SaveError::InvalidState)?;
            self.state
                .validate_industry_binding(registry)
                .map_err(SaveError::InvalidState)?;
        }
        self.state
            .validate_fire_targets()
            .map_err(SaveError::InvalidState)?;
        if let Some(opponent) = self.state.opponent() {
            opponent
                .validate_bounds(self.saved_tick())
                .map_err(SaveError::InvalidState)?;
            if self.state.production.len() != 2
                || !self.state.production.contains_key(&opponent.country)
                || self.country_binding.is_none()
                || self.river_binding.is_none()
                || self.supply_binding.is_none()
                || self.state.playable_encounter().is_some()
            {
                return Err(SaveError::InvalidState(
                    "incomplete opponent environment".into(),
                ));
            }
        }
        if let Some(binding) = &self.country_binding {
            binding
                .registry
                .validate(
                    &self.state,
                    self.supply_binding.as_ref().and_then(|s| s.config()),
                    binding.personnel.is_some(),
                )
                .map_err(SaveError::InvalidState)?;
            if let Some(personnel) = &binding.personnel {
                if !personnel.personnel.enabled() {
                    return Err(SaveError::InvalidState(
                        "empty national personnel binding".into(),
                    ));
                }
                personnel
                    .personnel
                    .validate_bounds()
                    .map_err(SaveError::InvalidState)?;
                personnel
                    .command
                    .validate_bounds()
                    .map_err(SaveError::InvalidState)?;
            }
        }
        if let Some(binding) = &self.personnel_binding {
            binding
                .personnel
                .validate_bounds()
                .map_err(SaveError::InvalidState)?;
            if !binding.personnel.enabled() {
                return Err(SaveError::InvalidState(
                    "disabled personnel must use the legacy save envelope".into(),
                ));
            }
            binding
                .command
                .validate_bounds()
                .map_err(SaveError::InvalidState)?;
        }
        if let Some(groups) = &self.battle_group_binding {
            groups
                .validate_bounds(self.state.clock().elapsed())
                .map_err(SaveError::InvalidState)?;
            if groups.is_pristine() {
                return Err(SaveError::InvalidState(
                    "pristine battle-group authority must use its legacy envelope".into(),
                ));
            }
        }
        if let Some(logistics) = &self.logistics_binding {
            if self.supply_binding.is_none() {
                return Err(SaveError::LogisticsMismatch);
            }
            let encounter = self
                .state
                .playable_encounter()
                .ok_or(SaveError::LogisticsMismatch)?;
            logistics
                .validate_saved(encounter, self.state.clock().elapsed())
                .map_err(SaveError::InvalidState)?;
        }
        if let Some(binding) = &self.river_binding {
            if !valid_digest(&binding.fingerprint) {
                return Err(SaveError::RiverMismatch);
            }
            binding.rules.validate().map_err(SaveError::InvalidState)?;
        }
        if let Some(supply) = &self.supply_binding {
            self.state
                .validate_supply_snapshot(supply)
                .map_err(SaveError::InvalidState)?;
            if supply.config().is_none() {
                return Err(SaveError::SupplyMismatch);
            }
        }
        if !valid_digest(&self.map_fingerprint) {
            return Err(SaveError::InvalidState("invalid map fingerprint".into()));
        }
        self.state.validate_persistence_bounds()?;
        if self.artillery_geography.is_some() != self.state.has_artillery() {
            return Err(SaveError::InvalidState(
                "missing or unexpected artillery geography".into(),
            ));
        }
        self.state
            .validate_artillery_records()
            .map_err(SaveError::InvalidState)?;
        // A Battalion converts at most one delivered point per distribution.
        // The supply binding, unlike the frozen state's empty cache, retains
        // the validated cadence. Supply-off games have no deliveries.
        let cycles = self
            .supply_binding
            .as_ref()
            .map_or(0, crate::SupplyState::completed_cycles);
        if self
            .state
            .artillery
            .records
            .values()
            .any(|record| record.supply_spent > cycles)
        {
            return Err(SaveError::InvalidState(
                "artillery replenishment exceeds completed supply cycles".into(),
            ));
        }
        if self.oob.formations.len() > 65_536
            || self.oob.operational_assignments.len() > 65_536
            || self
                .oob
                .formations
                .iter()
                .any(|f| f.technical_label().len() > 256)
        {
            return Err(SaveError::InvalidState("OOB record budget exceeded".into()));
        }
        self.state
            .handoffs
            .validate_bounds(self.saved_tick())
            .map_err(SaveError::InvalidState)?;
        let oob = crate::OrderOfBattle::with_independence(
            self.oob.clone(),
            self.state.units(),
            &self.state.handoffs.independence,
        )
        .map_err(|e| SaveError::InvalidState(e.to_string()))?;
        if self.state.equipment_enabled()
            && let Some(binding) = &self.country_binding
        {
            self.state
                .validate_distribution_for(&oob, &binding.registry)
                .map_err(SaveError::InvalidState)?;
        }
        self.state
            .validate_lifecycle(&oob)
            .map_err(SaveError::InvalidState)?;
        self.state
            .validate_force_policy(&oob)
            .map_err(SaveError::InvalidState)?;
        self.state
            .validate_mission_formations(&oob)
            .map_err(SaveError::InvalidState)?;
        self.state
            .validate_tactical_advance_scopes(&oob)
            .map_err(SaveError::InvalidState)?;
        Ok(())
    }

    fn needs_battalion_envelope(&self) -> bool {
        self.state.lifecycle != Default::default()
            || self.state.units().any(|u| {
                u.battalion_type()
                    .is_some_and(|b| b != crate::BattalionType::Infantry)
                    || u.disposition() == crate::UnitDisposition::Disbanded
            })
            || self
                .state
                .orders()
                .any(|o| o.waypoints().any(|w| w.march_pace().is_some()))
    }

    fn handoff_bytes(&self) -> Result<Vec<u8>, SaveError> {
        codec()
            .serialize(&(
                self,
                &self.river_binding,
                &self.supply_binding,
                &self.logistics_binding,
                &self.battle_group_binding,
                &self.personnel_binding,
                &self.country_binding,
                &self.state.handoffs,
            ))
            .map_err(codec_error)
    }

    #[must_use]
    pub fn saved_tick(&self) -> SimTick {
        self.state.clock().elapsed()
    }

    #[must_use]
    pub fn map_fingerprint(&self) -> &str {
        &self.map_fingerprint
    }

    /// Deterministic authority-only encoding suitable for continuation evidence.
    pub fn canonical_bytes(&self) -> Result<Vec<u8>, SaveError> {
        let bytes = self.pre_equipment_bytes()?;
        if !self.state.equipment_enabled() {
            return Ok(bytes);
        }
        codec()
            .serialize(&(
                EQUIPMENT_SAVE_FORMAT_VERSION,
                EQUIPMENT_RULES,
                bytes,
                &self.state.equipment,
                &self.state.equipment_industry,
                &self.state.equipment_distribution,
            ))
            .map_err(codec_error)
    }

    fn pre_equipment_bytes(&self) -> Result<Vec<u8>, SaveError> {
        let bytes = self.pre_designer_bytes()?;
        if self.has_design_envelope() {
            codec()
                .serialize(&(
                    FORMATION_DESIGNER_SAVE_FORMAT_VERSION,
                    self.state.templates.design_rules_version(),
                    bytes,
                    &self.state.templates,
                    &self.state.artillery.targets,
                ))
                .map_err(codec_error)
        } else {
            Ok(bytes)
        }
    }

    fn has_design_envelope(&self) -> bool {
        !self.state.templates.is_empty() || !self.state.artillery.targets.is_empty()
    }

    fn pre_designer_bytes(&self) -> Result<Vec<u8>, SaveError> {
        let legacy = self.legacy_canonical_bytes()?;
        if let Some(geography) = self.artillery_geography {
            let material = (
                ARTILLERY_SAVE_FORMAT_VERSION,
                legacy,
                &self.state.frontage_missions,
                &self.state.offensive_recovery,
                &self.state.force_policy,
                &self.state.tactical_advance_scopes,
                &self.state.player_orders,
                &self.state.transport,
                CATALOGUE_VERSION,
                &self.state.lifecycle,
                ARTILLERY_RULES_VERSION,
                geography,
                &self.state.artillery,
            );
            if self.state.uses_combat_support() {
                codec().serialize(&(
                    COMBAT_SUPPORT_SAVE_FORMAT_VERSION,
                    material,
                    SUPPORT_RULES_VERSION,
                    &self.state.artillery.local,
                ))
            } else {
                codec().serialize(&material)
            }
            .map_err(codec_error)
        } else if self.needs_battalion_envelope() {
            codec()
                .serialize(&(
                    BATTALION_SAVE_FORMAT_VERSION,
                    legacy,
                    &self.state.frontage_missions,
                    &self.state.offensive_recovery,
                    &self.state.force_policy,
                    &self.state.tactical_advance_scopes,
                    &self.state.player_orders,
                    &self.state.transport,
                    CATALOGUE_VERSION,
                    &self.state.lifecycle,
                ))
                .map_err(codec_error)
        } else if self.state.transport.present() {
            codec()
                .serialize(&(
                    REDEPLOYMENT_SAVE_FORMAT_VERSION,
                    legacy,
                    &self.state.frontage_missions,
                    &self.state.offensive_recovery,
                    &self.state.force_policy,
                    &self.state.tactical_advance_scopes,
                    &self.state.player_orders,
                    &self.state.transport,
                ))
                .map_err(codec_error)
        } else if !self.state.player_orders.is_empty() {
            codec()
                .serialize(&(
                    PLAYER_ORDER_SAVE_FORMAT_VERSION,
                    legacy,
                    &self.state.frontage_missions,
                    &self.state.offensive_recovery,
                    &self.state.force_policy,
                    &self.state.tactical_advance_scopes,
                    &self.state.player_orders,
                ))
                .map_err(codec_error)
        } else if !self.state.tactical_advance_scopes.is_empty() {
            codec()
                .serialize(&(
                    TACTICAL_ADVANCE_SAVE_FORMAT_VERSION,
                    legacy,
                    &self.state.frontage_missions,
                    &self.state.offensive_recovery,
                    &self.state.force_policy,
                    &self.state.tactical_advance_scopes,
                ))
                .map_err(codec_error)
        } else if self.state.force_policy.present() {
            codec()
                .serialize(&(
                    FORCE_POLICY_SAVE_FORMAT_VERSION,
                    legacy,
                    &self.state.frontage_missions,
                    &self.state.offensive_recovery,
                    &self.state.force_policy,
                ))
                .map_err(codec_error)
        } else if self.state.frontage_missions.present() || self.state.offensive_recovery.present()
        {
            codec()
                .serialize(&(
                    FRONTAGE_MISSION_SAVE_FORMAT_VERSION,
                    legacy,
                    &self.state.frontage_missions,
                    &self.state.offensive_recovery,
                ))
                .map_err(codec_error)
        } else {
            Ok(legacy)
        }
    }

    fn legacy_canonical_bytes(&self) -> Result<Vec<u8>, SaveError> {
        if let Some(opponent) = self.state.opponent() {
            codec()
                .serialize(&(
                    self.handoff_bytes()?,
                    &self.state.intelligence,
                    &self.state.production,
                    opponent,
                ))
                .map_err(codec_error)
        } else if !self.state.production.is_empty() {
            codec()
                .serialize(&(
                    self.handoff_bytes()?,
                    &self.state.intelligence,
                    &self.state.production,
                ))
                .map_err(codec_error)
        } else if self.state.intelligence.present() {
            codec()
                .serialize(&(
                    self,
                    &self.river_binding,
                    &self.supply_binding,
                    &self.logistics_binding,
                    &self.battle_group_binding,
                    &self.personnel_binding,
                    &self.country_binding,
                    &self.state.handoffs,
                    &self.state.intelligence,
                ))
                .map_err(codec_error)
        } else if !self.state.handoffs.is_pristine() {
            self.handoff_bytes()
        } else if let Some(countries) = &self.country_binding {
            codec()
                .serialize(&(
                    self,
                    &self.river_binding,
                    &self.supply_binding,
                    &self.logistics_binding,
                    &self.battle_group_binding,
                    countries,
                ))
                .map_err(codec_error)
        } else if let Some(personnel) = &self.personnel_binding {
            codec()
                .serialize(&(
                    self,
                    &self.river_binding,
                    &self.supply_binding,
                    &self.logistics_binding,
                    &self.battle_group_binding,
                    personnel,
                ))
                .map_err(codec_error)
        } else if let Some(groups) = &self.battle_group_binding {
            codec()
                .serialize(&(
                    self,
                    &self.river_binding,
                    &self.supply_binding,
                    &self.logistics_binding,
                    groups,
                ))
                .map_err(codec_error)
        } else if let Some(logistics) = &self.logistics_binding {
            codec()
                .serialize(&(self, &self.river_binding, &self.supply_binding, logistics))
                .map_err(codec_error)
        } else if let Some(supply) = &self.supply_binding {
            codec()
                .serialize(&(self, &self.river_binding, supply))
                .map_err(codec_error)
        } else if let Some(binding) = &self.river_binding {
            codec().serialize(&(self, binding)).map_err(codec_error)
        } else {
            codec().serialize(self).map_err(codec_error)
        }
    }

    pub fn canonical_digest(&self) -> Result<String, SaveError> {
        Ok(blake3::hash(&self.canonical_bytes()?).to_hex().to_string())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SaveError {
    TooLarge,
    InvalidHeader,
    UnsupportedVersion(u32),
    IntegrityMismatch,
    MapMismatch,
    RiverMismatch,
    SupplyMismatch,
    LogisticsMismatch,
    Codec(String),
    InvalidState(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => f.write_str("save exceeds the 64 MiB decoding budget"),
            Self::InvalidHeader => f.write_str("save header or length is invalid"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported save format version {v}"),
            Self::IntegrityMismatch => f.write_str("save integrity check failed"),
            Self::MapMismatch => {
                f.write_str("saved map fingerprint does not match the loaded immutable map")
            }
            Self::RiverMismatch => f.write_str(
                "saved river rules/index binding does not match the loaded immutable environment",
            ),
            Self::SupplyMismatch => f.write_str(
                "saved supply rules/sources do not match the selected scenario environment",
            ),
            Self::LogisticsMismatch => {
                f.write_str("saved logistics commander does not match the selected opt-in policy")
            }
            Self::Codec(e) => write!(f, "save decoding/encoding failed: {e}"),
            Self::InvalidState(e) => write!(f, "invalid saved simulation: {e}"),
        }
    }
}
impl Error for SaveError {}

/// Encodes one owned snapshot. Filesystem work belongs to the application adapter.
pub fn encode_save(
    metadata: &SaveMetadata,
    snapshot: &FrozenSimulation,
) -> Result<Vec<u8>, SaveError> {
    metadata.validate()?;
    snapshot.validate()?;
    metadata.validate_player(snapshot)?;
    if metadata.map_fingerprint != snapshot.map_fingerprint {
        return Err(SaveError::MapMismatch);
    }
    let roles = snapshot.needs_battalion_envelope();
    let (version, payload) = if roles
        || snapshot.artillery_geography.is_some()
        || snapshot.state.transport.present()
        || !snapshot.state.player_orders.is_empty()
        || !snapshot.state.tactical_advance_scopes.is_empty()
        || snapshot.state.force_policy.present()
        || snapshot.state.frontage_missions.present()
        || snapshot.state.offensive_recovery.present()
    {
        let production = (
            (
                metadata,
                snapshot,
                &snapshot.river_binding,
                &snapshot.supply_binding,
                &snapshot.logistics_binding,
                &snapshot.battle_group_binding,
                &snapshot.personnel_binding,
                &snapshot.country_binding,
                &snapshot.state.handoffs,
            ),
            &snapshot.state.intelligence,
            &snapshot.state.production,
        );
        let operational = (
            production,
            &snapshot.state.opponent,
            &snapshot.state.frontage_missions,
            &snapshot.state.offensive_recovery,
        );
        if let Some(geography) = snapshot.artillery_geography {
            let material = (
                operational,
                &snapshot.state.force_policy,
                &snapshot.state.tactical_advance_scopes,
                &snapshot.state.player_orders,
                &snapshot.state.transport,
                CATALOGUE_VERSION,
                &snapshot.state.lifecycle,
                ARTILLERY_RULES_VERSION,
                geography,
                &snapshot.state.artillery,
            );
            if snapshot.state.uses_combat_support() {
                (
                    COMBAT_SUPPORT_SAVE_FORMAT_VERSION,
                    codec()
                        .serialize(&(
                            material,
                            SUPPORT_RULES_VERSION,
                            &snapshot.state.artillery.local,
                        ))
                        .map_err(codec_error)?,
                )
            } else {
                (
                    ARTILLERY_SAVE_FORMAT_VERSION,
                    codec().serialize(&material).map_err(codec_error)?,
                )
            }
        } else if roles {
            (
                BATTALION_SAVE_FORMAT_VERSION,
                codec()
                    .serialize(&(
                        operational,
                        &snapshot.state.force_policy,
                        &snapshot.state.tactical_advance_scopes,
                        &snapshot.state.player_orders,
                        &snapshot.state.transport,
                        CATALOGUE_VERSION,
                        &snapshot.state.lifecycle,
                    ))
                    .map_err(codec_error)?,
            )
        } else if snapshot.state.transport.present() {
            (
                REDEPLOYMENT_SAVE_FORMAT_VERSION,
                codec()
                    .serialize(&(
                        operational,
                        &snapshot.state.force_policy,
                        &snapshot.state.tactical_advance_scopes,
                        &snapshot.state.player_orders,
                        &snapshot.state.transport,
                    ))
                    .map_err(codec_error)?,
            )
        } else if !snapshot.state.player_orders.is_empty() {
            (
                PLAYER_ORDER_SAVE_FORMAT_VERSION,
                codec()
                    .serialize(&(
                        operational,
                        &snapshot.state.force_policy,
                        &snapshot.state.tactical_advance_scopes,
                        &snapshot.state.player_orders,
                    ))
                    .map_err(codec_error)?,
            )
        } else if !snapshot.state.tactical_advance_scopes.is_empty() {
            (
                TACTICAL_ADVANCE_SAVE_FORMAT_VERSION,
                codec()
                    .serialize(&(
                        operational,
                        &snapshot.state.force_policy,
                        &snapshot.state.tactical_advance_scopes,
                    ))
                    .map_err(codec_error)?,
            )
        } else if snapshot.state.force_policy.present() {
            (
                FORCE_POLICY_SAVE_FORMAT_VERSION,
                codec()
                    .serialize(&(operational, &snapshot.state.force_policy))
                    .map_err(codec_error)?,
            )
        } else {
            (
                FRONTAGE_MISSION_SAVE_FORMAT_VERSION,
                codec().serialize(&operational).map_err(codec_error)?,
            )
        }
    } else if !snapshot.state.production.is_empty() {
        let production = (
            (
                metadata,
                snapshot,
                &snapshot.river_binding,
                &snapshot.supply_binding,
                &snapshot.logistics_binding,
                &snapshot.battle_group_binding,
                &snapshot.personnel_binding,
                &snapshot.country_binding,
                &snapshot.state.handoffs,
            ),
            &snapshot.state.intelligence,
            &snapshot.state.production,
        );
        if let Some(policy) = snapshot.state.opponent() {
            (
                OPPONENT_SAVE_FORMAT_VERSION,
                codec()
                    .serialize(&(production, policy))
                    .map_err(codec_error)?,
            )
        } else {
            (
                PRODUCTION_SAVE_FORMAT_VERSION,
                codec().serialize(&production).map_err(codec_error)?,
            )
        }
    } else if snapshot.state.intelligence.present() {
        (
            INTELLIGENCE_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    (
                        metadata,
                        snapshot,
                        &snapshot.river_binding,
                        &snapshot.supply_binding,
                        &snapshot.logistics_binding,
                        &snapshot.battle_group_binding,
                        &snapshot.personnel_binding,
                        &snapshot.country_binding,
                        &snapshot.state.handoffs,
                    ),
                    &snapshot.state.intelligence,
                ))
                .map_err(codec_error)?,
        )
    } else if !snapshot.state.handoffs.is_pristine() {
        // Tuples have no length prefix in the fixed bincode schema.
        (
            HANDOFF_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    metadata,
                    snapshot,
                    &snapshot.river_binding,
                    &snapshot.supply_binding,
                    &snapshot.logistics_binding,
                    &snapshot.battle_group_binding,
                    &snapshot.personnel_binding,
                    &snapshot.country_binding,
                    &snapshot.state.handoffs,
                ))
                .map_err(codec_error)?,
        )
    } else if let Some(countries) = &snapshot.country_binding {
        (
            COUNTRY_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    metadata,
                    snapshot,
                    &snapshot.river_binding,
                    &snapshot.supply_binding,
                    &snapshot.logistics_binding,
                    &snapshot.battle_group_binding,
                    countries,
                ))
                .map_err(codec_error)?,
        )
    } else if let Some(personnel) = &snapshot.personnel_binding {
        (
            PERSONNEL_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    metadata,
                    snapshot,
                    &snapshot.river_binding,
                    &snapshot.supply_binding,
                    &snapshot.logistics_binding,
                    &snapshot.battle_group_binding,
                    personnel,
                ))
                .map_err(codec_error)?,
        )
    } else if let Some(groups) = &snapshot.battle_group_binding {
        (
            BATTLE_GROUP_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    metadata,
                    snapshot,
                    &snapshot.river_binding,
                    &snapshot.supply_binding,
                    &snapshot.logistics_binding,
                    groups,
                ))
                .map_err(codec_error)?,
        )
    } else if let Some(logistics) = &snapshot.logistics_binding {
        (
            LOGISTICS_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    metadata,
                    snapshot,
                    &snapshot.river_binding,
                    &snapshot.supply_binding,
                    logistics,
                ))
                .map_err(codec_error)?,
        )
    } else if let Some(supply) = &snapshot.supply_binding {
        (
            SUPPLY_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(metadata, snapshot, &snapshot.river_binding, supply))
                .map_err(codec_error)?,
        )
    } else if let Some(binding) = &snapshot.river_binding {
        (
            RIVER_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(metadata, snapshot, binding))
                .map_err(codec_error)?,
        )
    } else {
        (
            SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(metadata, snapshot))
                .map_err(codec_error)?,
        )
    };
    let (version, payload) = if snapshot.has_design_envelope() {
        (
            FORMATION_DESIGNER_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    snapshot.state.templates.design_rules_version(),
                    version,
                    payload,
                    &snapshot.state.templates,
                    &snapshot.state.artillery.targets,
                ))
                .map_err(codec_error)?,
        )
    } else {
        (version, payload)
    };
    let (version, payload) = if snapshot.state.equipment_enabled() {
        (
            EQUIPMENT_SAVE_FORMAT_VERSION,
            codec()
                .serialize(&(
                    EQUIPMENT_RULES,
                    version,
                    payload,
                    &snapshot.state.equipment,
                    &snapshot.state.equipment_industry,
                    &snapshot.state.equipment_distribution,
                ))
                .map_err(codec_error)?,
        )
    } else {
        (version, payload)
    };
    if payload.len() > MAX_SAVE_BYTES.saturating_sub(HEADER_BYTES) {
        return Err(SaveError::TooLarge);
    }
    let mut bytes = Vec::with_capacity(HEADER_BYTES + payload.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&version.to_le_bytes());
    bytes.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    bytes.extend_from_slice(blake3::hash(&payload).as_bytes());
    bytes.extend_from_slice(&payload);
    Ok(bytes)
}

/// Rejects unsupported versions, corruption, trailing data and oversized input
/// before decoding. Bincode's read budget also bounds hostile collection lengths;
/// decoded collections receive logical bounds before any game state is exposed.
pub fn decode_save(bytes: &[u8]) -> Result<(SaveMetadata, FrozenSimulation), SaveError> {
    if bytes.len() > MAX_SAVE_BYTES {
        return Err(SaveError::TooLarge);
    }
    if bytes.len() < HEADER_BYTES || bytes.get(..8) != Some(MAGIC.as_slice()) {
        return Err(SaveError::InvalidHeader);
    }
    let version = u32::from_le_bytes(
        bytes[8..12]
            .try_into()
            .map_err(|_| SaveError::InvalidHeader)?,
    );
    if ![
        SAVE_FORMAT_VERSION,
        RIVER_SAVE_FORMAT_VERSION,
        SUPPLY_SAVE_FORMAT_VERSION,
        LOGISTICS_SAVE_FORMAT_VERSION,
        BATTLE_GROUP_SAVE_FORMAT_VERSION,
        PERSONNEL_SAVE_FORMAT_VERSION,
        COUNTRY_SAVE_FORMAT_VERSION,
        HANDOFF_SAVE_FORMAT_VERSION,
        INTELLIGENCE_SAVE_FORMAT_VERSION,
        PRODUCTION_SAVE_FORMAT_VERSION,
        OPPONENT_SAVE_FORMAT_VERSION,
        FRONTAGE_MISSION_SAVE_FORMAT_VERSION,
        FORCE_POLICY_SAVE_FORMAT_VERSION,
        TACTICAL_ADVANCE_SAVE_FORMAT_VERSION,
        PLAYER_ORDER_SAVE_FORMAT_VERSION,
        REDEPLOYMENT_SAVE_FORMAT_VERSION,
        BATTALION_SAVE_FORMAT_VERSION,
        ARTILLERY_SAVE_FORMAT_VERSION,
        COMBAT_SUPPORT_SAVE_FORMAT_VERSION,
        FORMATION_DESIGNER_SAVE_FORMAT_VERSION,
        EQUIPMENT_SAVE_FORMAT_VERSION,
    ]
    .contains(&version)
    {
        return Err(SaveError::UnsupportedVersion(version));
    }
    let length = u64::from_le_bytes(
        bytes[12..20]
            .try_into()
            .map_err(|_| SaveError::InvalidHeader)?,
    );
    if length != bytes.len().saturating_sub(HEADER_BYTES) as u64 {
        return Err(SaveError::InvalidHeader);
    }
    let payload = &bytes[HEADER_BYTES..];
    if blake3::hash(payload).as_bytes().as_slice() != &bytes[20..HEADER_BYTES] {
        return Err(SaveError::IntegrityMismatch);
    }
    // Each optional wrapper occurs at most once, in strictly decreasing order.
    let equipment = if version == EQUIPMENT_SAVE_FORMAT_VERSION {
        let envelope: EquipmentEnvelope = codec().deserialize(payload).map_err(codec_error)?;
        if envelope.0 != EQUIPMENT_RULES
            || !(PRODUCTION_SAVE_FORMAT_VERSION..=FORMATION_DESIGNER_SAVE_FORMAT_VERSION)
                .contains(&envelope.1)
            || codec().serialize(&envelope).map_err(codec_error)? != payload
        {
            return Err(SaveError::InvalidState("Invalid equipment envelope".into()));
        }
        Some(envelope)
    } else {
        None
    };
    let (version, payload) = equipment
        .as_ref()
        .map_or((version, payload), |e| (e.1, e.2.as_slice()));
    let design = if version == FORMATION_DESIGNER_SAVE_FORMAT_VERSION {
        let envelope: DesignEnvelope = codec().deserialize(payload).map_err(codec_error)?;
        if envelope.0 != envelope.3.design_rules_version()
            || !(SAVE_FORMAT_VERSION..=COMBAT_SUPPORT_SAVE_FORMAT_VERSION).contains(&envelope.1)
            || (envelope.3.is_empty() && envelope.4.is_empty())
            || codec().serialize(&envelope).map_err(codec_error)? != payload
        {
            return Err(SaveError::InvalidState("Invalid design envelope".into()));
        }
        Some(envelope)
    } else {
        None
    };
    let (version, payload) = design
        .as_ref()
        .map_or((version, payload), |e| (e.1, e.2.as_slice()));
    let (metadata, mut snapshot, canonical) = if matches!(
        version,
        FRONTAGE_MISSION_SAVE_FORMAT_VERSION
            | FORCE_POLICY_SAVE_FORMAT_VERSION
            | TACTICAL_ADVANCE_SAVE_FORMAT_VERSION
            | PLAYER_ORDER_SAVE_FORMAT_VERSION
            | REDEPLOYMENT_SAVE_FORMAT_VERSION
            | BATTALION_SAVE_FORMAT_VERSION
            | ARTILLERY_SAVE_FORMAT_VERSION
            | COMBAT_SUPPORT_SAVE_FORMAT_VERSION
    ) {
        let mut player_orders = std::collections::BTreeSet::new();
        let mut transport = crate::state::redeployment::Transport::default();
        let mut lifecycle = crate::state::CommandLifecycle::default();
        let mut artillery = Default::default();
        let mut geography = None;
        let (decoded, force_policy, scopes, canonical) = if version >= ARTILLERY_SAVE_FORMAT_VERSION
        {
            let (envelope, canonical) = if version == COMBAT_SUPPORT_SAVE_FORMAT_VERSION {
                let (mut material, rules, reports): SupportSavePayload =
                    codec().deserialize(payload).map_err(codec_error)?;
                if rules != SUPPORT_RULES_VERSION {
                    return Err(SaveError::InvalidState(
                        "unknown combat support rules".into(),
                    ));
                }
                let canonical = codec()
                    .serialize(&(&material, rules, &reports))
                    .map_err(codec_error)?;
                material.9.local = reports;
                (material, canonical)
            } else {
                let material: ArtillerySavePayload =
                    codec().deserialize(payload).map_err(codec_error)?;
                let canonical = codec().serialize(&material).map_err(codec_error)?;
                (material, canonical)
            };
            if envelope.5 != CATALOGUE_VERSION || envelope.7 != ARTILLERY_RULES_VERSION {
                return Err(SaveError::InvalidState(
                    "unknown artillery or Battalion rules".into(),
                ));
            }
            transport = envelope.4;
            player_orders = envelope.3;
            lifecycle = envelope.6;
            geography = Some(envelope.8);
            artillery = envelope.9;
            (envelope.0, envelope.1, envelope.2, canonical)
        } else if version == BATTALION_SAVE_FORMAT_VERSION {
            let envelope: (
                FrontageMissionSavePayload,
                crate::state::intelligence::ForcePolicyState,
                std::collections::BTreeMap<FrontLineOrderId, crate::state::TacticalAdvanceScope>,
                std::collections::BTreeSet<crate::UnitId>,
                crate::state::redeployment::Transport,
                u16,
                crate::state::CommandLifecycle,
            ) = codec().deserialize(payload).map_err(codec_error)?;
            if envelope.5 != CATALOGUE_VERSION {
                return Err(SaveError::InvalidState(
                    "unknown Battalion catalogue".into(),
                ));
            }
            let canonical = codec().serialize(&envelope).map_err(codec_error)?;
            transport = envelope.4;
            player_orders = envelope.3;
            lifecycle = envelope.6;
            (envelope.0, envelope.1, envelope.2, canonical)
        } else if version == REDEPLOYMENT_SAVE_FORMAT_VERSION {
            let envelope: (
                FrontageMissionSavePayload,
                crate::state::intelligence::ForcePolicyState,
                std::collections::BTreeMap<FrontLineOrderId, crate::state::TacticalAdvanceScope>,
                std::collections::BTreeSet<crate::UnitId>,
                crate::state::redeployment::Transport,
            ) = codec().deserialize(payload).map_err(codec_error)?;
            if !envelope.4.present() {
                return Err(SaveError::InvalidState("empty transport envelope".into()));
            }
            let canonical = codec().serialize(&envelope).map_err(codec_error)?;
            transport = envelope.4;
            player_orders = envelope.3;
            (envelope.0, envelope.1, envelope.2, canonical)
        } else if version == PLAYER_ORDER_SAVE_FORMAT_VERSION {
            let envelope: (
                FrontageMissionSavePayload,
                crate::state::intelligence::ForcePolicyState,
                std::collections::BTreeMap<FrontLineOrderId, crate::state::TacticalAdvanceScope>,
                std::collections::BTreeSet<crate::UnitId>,
            ) = codec().deserialize(payload).map_err(codec_error)?;
            if envelope.3.is_empty() {
                return Err(SaveError::InvalidState(
                    "empty player order envelope".into(),
                ));
            }
            let canonical = codec().serialize(&envelope).map_err(codec_error)?;
            player_orders = envelope.3;
            (envelope.0, envelope.1, envelope.2, canonical)
        } else if version == TACTICAL_ADVANCE_SAVE_FORMAT_VERSION {
            let triple: (
                FrontageMissionSavePayload,
                crate::state::intelligence::ForcePolicyState,
                std::collections::BTreeMap<FrontLineOrderId, crate::state::TacticalAdvanceScope>,
            ) = codec().deserialize(payload).map_err(codec_error)?;
            if triple.2.is_empty() {
                return Err(SaveError::InvalidState(
                    "empty tactical advance envelope".into(),
                ));
            }
            let canonical = codec().serialize(&triple).map_err(codec_error)?;
            (triple.0, triple.1, triple.2, canonical)
        } else if version == FORCE_POLICY_SAVE_FORMAT_VERSION {
            let pair: (
                FrontageMissionSavePayload,
                crate::state::intelligence::ForcePolicyState,
            ) = codec().deserialize(payload).map_err(codec_error)?;
            if !pair.1.present() {
                return Err(SaveError::InvalidState(
                    "empty force policy envelope".into(),
                ));
            }
            let canonical = codec().serialize(&pair).map_err(codec_error)?;
            (pair.0, pair.1, Default::default(), canonical)
        } else {
            let decoded: FrontageMissionSavePayload =
                codec().deserialize(payload).map_err(codec_error)?;
            let canonical = codec().serialize(&decoded).map_err(codec_error)?;
            (decoded, Default::default(), Default::default(), canonical)
        };
        let (
            (
                (
                    metadata,
                    mut snapshot,
                    rivers,
                    supply,
                    logistics,
                    groups,
                    personnel,
                    countries,
                    handoffs,
                ),
                intelligence,
                production,
            ),
            opponent,
            missions,
            recovery,
        ) = decoded;
        if (version < BATTALION_SAVE_FORMAT_VERSION
            && !transport.present()
            && player_orders.is_empty()
            && scopes.is_empty()
            && !force_policy.present()
            && !missions.present()
            && !recovery.present())
            || (personnel.is_some() && countries.is_some())
            || ((!production.is_empty() || opponent.is_some())
                && (countries.is_none() || supply.is_none()))
        {
            return Err(SaveError::InvalidState(
                "invalid operational authority envelope".into(),
            ));
        }
        snapshot.river_binding = rivers;
        snapshot.supply_binding = supply;
        snapshot.logistics_binding = logistics;
        snapshot.battle_group_binding = groups;
        snapshot.personnel_binding = personnel;
        snapshot.country_binding = countries;
        snapshot.state.handoffs = handoffs;
        snapshot.state.production = production;
        snapshot.state.opponent = opponent;
        snapshot.state.intelligence = intelligence;
        snapshot.state.frontage_missions = missions;
        snapshot.state.offensive_recovery = recovery;
        snapshot.state.force_policy = force_policy;
        snapshot.state.tactical_advance_scopes = scopes;
        snapshot.state.player_orders = player_orders;
        snapshot.state.transport = transport;
        snapshot.state.lifecycle = lifecycle;
        snapshot.state.artillery = artillery;
        snapshot.artillery_geography = geography;
        (metadata, snapshot, canonical)
    } else if matches!(
        version,
        HANDOFF_SAVE_FORMAT_VERSION
            | INTELLIGENCE_SAVE_FORMAT_VERSION
            | PRODUCTION_SAVE_FORMAT_VERSION
            | OPPONENT_SAVE_FORMAT_VERSION
    ) {
        let mut production = crate::production::Production::default();
        let mut opponent = None;
        let (decoded, intelligence, canonical) = if matches!(
            version,
            PRODUCTION_SAVE_FORMAT_VERSION | OPPONENT_SAVE_FORMAT_VERSION
        ) {
            let (payload, canonical) = if version == OPPONENT_SAVE_FORMAT_VERSION {
                let pair: (ProductionSavePayload, crate::Opponent) =
                    codec().deserialize(payload).map_err(codec_error)?;
                let canonical = codec().serialize(&pair).map_err(codec_error)?;
                opponent = Some(pair.1);
                (pair.0, canonical)
            } else {
                let production: ProductionSavePayload =
                    codec().deserialize(payload).map_err(codec_error)?;
                let canonical = codec().serialize(&production).map_err(codec_error)?;
                (production, canonical)
            };
            if payload.2.is_empty()
                || payload.0.6.is_some()
                || payload.0.7.is_none()
                || payload.0.3.is_none()
            {
                return Err(SaveError::InvalidState(
                    "invalid production envelope".into(),
                ));
            }
            production = payload.2;
            (payload.0, payload.1, canonical)
        } else if version == INTELLIGENCE_SAVE_FORMAT_VERSION {
            let pair: (HandoffSavePayload, crate::state::intelligence::Intelligence) =
                codec().deserialize(payload).map_err(codec_error)?;
            let canonical = codec().serialize(&pair).map_err(codec_error)?;
            if !pair.1.present() || (pair.0.6.is_some() && pair.0.7.is_some()) {
                return Err(SaveError::InvalidState(
                    "invalid intelligence envelope".into(),
                ));
            }
            (pair.0, pair.1, canonical)
        } else {
            let decoded: HandoffSavePayload = codec().deserialize(payload).map_err(codec_error)?;
            let canonical = codec().serialize(&decoded).map_err(codec_error)?;
            (decoded, Default::default(), canonical)
        };
        let (
            metadata,
            mut snapshot,
            rivers,
            supply,
            logistics,
            groups,
            personnel,
            countries,
            handoffs,
        ) = decoded;
        if version == HANDOFF_SAVE_FORMAT_VERSION
            && (handoffs.is_pristine() || (personnel.is_some() == countries.is_some()))
        {
            return Err(SaveError::InvalidState("invalid handoff envelope".into()));
        }
        snapshot.river_binding = rivers;
        snapshot.supply_binding = supply;
        snapshot.logistics_binding = logistics;
        snapshot.battle_group_binding = groups;
        snapshot.personnel_binding = personnel;
        snapshot.country_binding = countries;
        snapshot.state.handoffs = handoffs;
        snapshot.state.production = production;
        snapshot.state.opponent = opponent;
        snapshot.state.intelligence = intelligence;
        (metadata, snapshot, canonical)
    } else if version == COUNTRY_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, rivers, supply, logistics, groups, countries): CountrySavePayload =
            codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(
                &metadata, &snapshot, &rivers, &supply, &logistics, &groups, &countries,
            ))
            .map_err(codec_error)?;
        snapshot.river_binding = rivers;
        snapshot.supply_binding = supply;
        snapshot.logistics_binding = logistics;
        snapshot.battle_group_binding = groups;
        snapshot.country_binding = Some(countries);
        (metadata, snapshot, canonical)
    } else if version == PERSONNEL_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, rivers, supply, logistics, groups, personnel): PersonnelSavePayload =
            codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(
                &metadata, &snapshot, &rivers, &supply, &logistics, &groups, &personnel,
            ))
            .map_err(codec_error)?;
        snapshot.river_binding = rivers;
        snapshot.supply_binding = supply;
        snapshot.logistics_binding = logistics;
        snapshot.battle_group_binding = groups;
        snapshot.personnel_binding = Some(personnel);
        (metadata, snapshot, canonical)
    } else if version == BATTLE_GROUP_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, rivers, supply, logistics, groups): (
            SaveMetadata,
            Box<FrozenSimulation>,
            Option<RiverSaveBinding>,
            Option<crate::SupplyState>,
            Option<crate::LogisticsCommanderState>,
            crate::BattleGroups,
        ) = codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot, &rivers, &supply, &logistics, &groups))
            .map_err(codec_error)?;
        snapshot.river_binding = rivers;
        snapshot.supply_binding = supply;
        snapshot.logistics_binding = logistics;
        snapshot.battle_group_binding = Some(groups);
        (metadata, snapshot, canonical)
    } else if version == LOGISTICS_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, rivers, supply, logistics): (
            SaveMetadata,
            Box<FrozenSimulation>,
            Option<RiverSaveBinding>,
            Option<crate::SupplyState>,
            crate::LogisticsCommanderState,
        ) = codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot, &rivers, &supply, &logistics))
            .map_err(codec_error)?;
        snapshot.river_binding = rivers;
        snapshot.supply_binding = supply;
        snapshot.logistics_binding = Some(logistics);
        (metadata, snapshot, canonical)
    } else if version == SUPPLY_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, rivers, supply): (
            SaveMetadata,
            Box<FrozenSimulation>,
            Option<RiverSaveBinding>,
            crate::SupplyState,
        ) = codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot, &rivers, &supply))
            .map_err(codec_error)?;
        snapshot.river_binding = rivers;
        snapshot.supply_binding = Some(supply);
        (metadata, snapshot, canonical)
    } else if version == RIVER_SAVE_FORMAT_VERSION {
        let (metadata, mut snapshot, binding): (
            SaveMetadata,
            Box<FrozenSimulation>,
            RiverSaveBinding,
        ) = codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot, &binding))
            .map_err(codec_error)?;
        snapshot.river_binding = Some(binding);
        (metadata, snapshot, canonical)
    } else {
        let (metadata, snapshot): (SaveMetadata, Box<FrozenSimulation>) =
            codec().deserialize(payload).map_err(codec_error)?;
        let canonical = codec()
            .serialize(&(&metadata, &snapshot))
            .map_err(codec_error)?;
        (metadata, snapshot, canonical)
    };
    if (version >= BATTALION_SAVE_FORMAT_VERSION)
        != (snapshot.needs_battalion_envelope() || snapshot.state.has_artillery())
        || (version >= ARTILLERY_SAVE_FORMAT_VERSION) != snapshot.state.has_artillery()
        || (version == COMBAT_SUPPORT_SAVE_FORMAT_VERSION) != snapshot.state.uses_combat_support()
    {
        return Err(SaveError::InvalidState(
            "Battalion authority envelope mismatch".into(),
        ));
    }
    // A decoded BTreeMap alone cannot prove that its input had unique keys.
    // Canonical byte equality rejects overwritten duplicates and unordered keys
    // throughout the whole schema, including nested continuation histories.
    if canonical != payload {
        return Err(SaveError::InvalidState(
            "noncanonical or duplicate saved keys".into(),
        ));
    }
    if let Some((_, _, _, templates, targets)) = design {
        snapshot.state.templates = templates;
        snapshot.state.artillery.targets = targets;
    }
    if let Some((_, _, _, inventory, industry, distribution)) = equipment {
        snapshot.state.equipment = inventory;
        snapshot.state.equipment_industry = industry;
        snapshot.state.equipment_distribution = distribution;
        if !snapshot.state.equipment_enabled() {
            return Err(SaveError::InvalidState(
                "Missing equipment authority".into(),
            ));
        }
    }
    metadata.validate()?;
    snapshot.validate()?;
    metadata.validate_player(&snapshot)?;
    if metadata.map_fingerprint != snapshot.map_fingerprint {
        return Err(SaveError::MapMismatch);
    }
    Ok((metadata, *snapshot))
}

/// Hashes only ordered gameplay map content, with a domain/version prefix.
#[must_use]
pub fn map_fingerprint(map: &MicroHexMap) -> String {
    let mut hash = blake3::Hasher::new();
    hash.update(b"ech-authoritative-map-v1\0");
    hash.update(&(map.len() as u64).to_le_bytes());
    for tile in map.iter() {
        hash.update(&tile.coordinate().q().to_le_bytes());
        hash.update(&tile.coordinate().r().to_le_bytes());
        hash.update(&tile.elevation().units().to_le_bytes());
        hash.update(&[
            match tile.terrain() {
                ech_core::TerrainClass::Plains => 0,
                ech_core::TerrainClass::Hills => 1,
                ech_core::TerrainClass::Mountains => 2,
            },
            u8::from(tile.is_traversable()),
        ]);
    }
    hash.finalize().to_hex().to_string()
}

// V18 and later bind physical centres. Earlier terrain-only fingerprints remain byte-identical.
fn artillery_geography(map: &MicroHexMap) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(b"ech-physical-geography-v1");
    for tile in map.iter() {
        let cell = tile.coordinate();
        if let Some(key) = map.geography_key(cell) {
            hash.update(&cell.q().to_le_bytes());
            hash.update(&cell.r().to_le_bytes());
            for n in key {
                hash.update(&n.to_le_bytes());
            }
        }
    }
    *hash.finalize().as_bytes()
}

fn valid_digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn codec() -> impl Options {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(MAX_SAVE_BYTES as u64)
        .reject_trailing_bytes()
}
fn codec_error(error: Box<bincode::ErrorKind>) -> SaveError {
    if matches!(*error, bincode::ErrorKind::SizeLimit) {
        SaveError::TooLarge
    } else {
        SaveError::Codec(error.to_string())
    }
}

#[cfg(test)]
mod supply_tests {
    use super::*;
    use crate::{
        MovementProfile, SupplyConfig, SupplySource, SupplySourceId, TerritorialControl, Unit,
        UnitId,
    };

    fn fixture() -> (GameState, SupplyConfig, SaveMetadata) {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = GameState::new(map);
        let cells = state
            .map()
            .iter()
            .map(|tile| tile.coordinate())
            .collect::<Vec<_>>();
        for cell in cells {
            state
                .set_control(cell, TerritorialControl::Controlled(FactionId::SideA))
                .unwrap();
        }
        for id in 1..=3 {
            state
                .insert_unit(Unit::new(
                    UnitId::new(id),
                    FactionId::SideA,
                    "Supply save fixture",
                    MicroHexCoord::new(id as i32 - 2, 0),
                    MovementProfile::ProvisionalGround,
                ))
                .unwrap();
        }
        let config = SupplyConfig::v1(vec![SupplySource {
            id: SupplySourceId::new(1),
            faction: FactionId::SideA,
            location: MicroHexCoord::new(0, 0),
            output_per_cycle: 5,
            range_cost: 20,
        }]);
        state.enable_supply(config.clone()).unwrap();
        state.advance_ticks(5);
        let metadata = SaveMetadata {
            name: "Supply test".into(),
            scenario: "supply-test-v1".into(),
            map_fingerprint: map_fingerprint(state.map()),
            content_fingerprint: config.fingerprint(),
            player_faction: None,
            objective_demo: None,
        };
        (state, config, metadata)
    }

    #[test]
    fn artillery_refills_require_a_completed_distribution_even_when_ledgers_balance() {
        let at = MicroHexCoord::new(0, 0);
        let side = FactionId::SideA;
        let id = UnitId::new(1);
        let config = SupplyConfig::v1(vec![SupplySource {
            id: SupplySourceId::new(1),
            faction: side,
            location: at,
            output_per_cycle: 8,
            range_cost: 5,
        }]);
        for supply_enabled in [false, true] {
            let mut map = ech_core::MicroHexMap::new();
            map.insert(ech_core::MicroHexTile::new(
                at,
                ech_core::TerrainClass::Plains,
                ech_core::Elevation::new(0),
                true,
            ))
            .unwrap();
            let mut game = GameState::new(map);
            game.set_control(at, TerritorialControl::Controlled(side))
                .unwrap();
            game.insert_unit(Unit::new_battalion(
                id,
                side,
                "Artillery",
                at,
                crate::BattalionType::LightArtillery,
            ))
            .unwrap();
            let record = game.artillery.records.get_mut(&id).unwrap();
            record.initial_ammunition = 1;
            record.ammunition = 1;
            if supply_enabled {
                game.enable_supply(config.clone()).unwrap();
            }
            game.advance_ticks(config.cycle_ticks);
            let metadata = SaveMetadata {
                name: "Ammunition".into(),
                scenario: "artillery-supply-test".into(),
                map_fingerprint: map_fingerprint(game.map()),
                content_fingerprint: config.fingerprint(),
                player_faction: None,
                objective_demo: None,
            };
            let snapshot = FrozenSimulation::capture(&game).unwrap();
            let bytes = encode_save(&metadata, &snapshot).unwrap();
            let (_, mut decoded) = decode_save(&bytes).unwrap();
            let restored = if supply_enabled {
                decoded.clone().restore_with_supply_environment(
                    game.map().clone(),
                    crate::RiverCrossings::default(),
                    config.clone(),
                )
            } else {
                decoded.clone().restore(game.map().clone())
            }
            .unwrap();
            assert!(restored == game);
            let record = decoded.state.artillery.records.get_mut(&id).unwrap();
            assert_eq!(record.ammunition_resupplied, u64::from(supply_enabled));
            // Keep material conservation intact while inventing one extra delivery.
            record.ammunition += 1;
            record.ammunition_resupplied += 1;
            record.supply_spent += 1;
            assert!(decoded.state.validate_artillery_records().is_ok());
            assert!(matches!(encode_save(&metadata, &decoded),
                Err(SaveError::InvalidState(reason)) if reason.contains("completed supply cycles")));
        }
    }

    #[test]
    fn supply_envelope_retains_cadence_stock_remainders_and_has_no_load_refill() {
        let (mut state, config, metadata) = fixture();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        assert!(
            !snapshot
                .supply_binding
                .as_ref()
                .unwrap()
                .rationing_remainders
                .is_empty()
        );
        let before = snapshot.canonical_bytes().unwrap();
        let bytes = encode_save(&metadata, &snapshot).unwrap();
        assert_eq!(&bytes[8..12], &SUPPLY_SAVE_FORMAT_VERSION.to_le_bytes());
        let (_, decoded) = decode_save(&bytes).unwrap();
        assert_eq!(decoded.canonical_bytes().unwrap(), before);
        let mut restored = decoded
            .restore_with_supply_environment(
                state.map().clone(),
                crate::RiverCrossings::default(),
                config,
            )
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&restored)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            before
        );
        for _ in 0..36 {
            assert_eq!(
                state.advance_one_tick_detailed(),
                restored.advance_one_tick_detailed()
            );
            assert_eq!(
                FrozenSimulation::capture(&state)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap(),
                FrozenSimulation::capture(&restored)
                    .unwrap()
                    .canonical_bytes()
                    .unwrap()
            );
        }
    }

    #[test]
    fn supply_restore_rejects_environment_upgrades_and_wrong_authored_identity() {
        let (state, config, _) = fixture();
        let snapshot = FrozenSimulation::capture(&state).unwrap();
        assert_eq!(
            snapshot.clone().restore(state.map().clone()),
            Err(SaveError::SupplyMismatch)
        );
        assert_eq!(
            snapshot
                .clone()
                .restore_with_rivers(state.map().clone(), crate::RiverCrossings::default(),),
            Err(SaveError::SupplyMismatch)
        );
        let mut different = config.clone();
        different.sources[0].output_per_cycle += 1;
        assert_eq!(
            snapshot.restore_with_supply_environment(
                state.map().clone(),
                crate::RiverCrossings::default(),
                different,
            ),
            Err(SaveError::SupplyMismatch)
        );
        let old = GameState::new(state.map().clone());
        assert_eq!(
            FrozenSimulation::capture(&old)
                .unwrap()
                .restore_with_supply_environment(
                    old.map().clone(),
                    crate::RiverCrossings::default(),
                    config,
                ),
            Err(SaveError::SupplyMismatch)
        );
    }

    #[test]
    fn supply_save_host_validation_rejects_stock_cadence_rules_and_foreign_remainders() {
        let (state, _, _) = fixture();
        let original = FrozenSimulation::capture(&state).unwrap();
        for corruption in 0..8 {
            let mut snapshot = original.clone();
            let supply = snapshot.supply_binding.as_mut().unwrap();
            match corruption {
                0 => supply.stocks.get_mut(&UnitId::new(1)).unwrap().stock = u32::MAX,
                1 => supply.next_cycle_tick += 1,
                2 => supply.cycle += 1,
                3 => supply.config.as_mut().unwrap().version = 2,
                4 => supply.config.as_mut().unwrap().sources[0].faction = FactionId::SideB,
                5 => {
                    supply
                        .rationing_remainders
                        .insert((SupplySourceId::new(999), UnitId::new(1)), 1);
                }
                6 => {
                    supply
                        .rationing_remainders
                        .insert((SupplySourceId::new(1), UnitId::new(999)), 1);
                }
                _ => {
                    supply
                        .rationing_remainders
                        .insert((SupplySourceId::new(1), UnitId::new(1)), i64::MAX);
                }
            }
            assert!(
                snapshot.validate().is_err(),
                "corruption {corruption} passed host validation"
            );
        }
        let mut snapshot = original;
        snapshot
            .supply_binding
            .as_mut()
            .unwrap()
            .config
            .as_mut()
            .unwrap()
            .sources[0]
            .location = MicroHexCoord::new(999, 999);
        let config = snapshot
            .supply_binding
            .as_ref()
            .unwrap()
            .config()
            .unwrap()
            .clone();
        assert!(
            snapshot
                .restore_with_supply_environment(
                    state.map().clone(),
                    crate::RiverCrossings::default(),
                    config,
                )
                .is_err()
        );
    }
}

#[cfg(test)]
mod battle_group_tests {
    use super::*;
    use crate::{
        BattleGroupAction, BattleGroupCommandResult, BattleGroupId, BattleGroupRequest,
        CommandResult, GameCommand, UnitId,
    };

    fn fixture() -> GameState {
        let map = ech_core::generate_synthetic_map(ech_core::SyntheticMapConfig::demonstration())
            .unwrap();
        let mut state = crate::build_provisional_scenario(map).unwrap();
        let preview = state
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: FactionId::SideA,
                action: BattleGroupAction::Create {
                    host: FormationId::new(112),
                    name: "Persistent provenance".into(),
                    loan_units: [1001, 1020].map(UnitId::new).to_vec(),
                    duration_ticks: Some(16),
                },
            })
            .unwrap();
        let result = state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ApplyBattleGroup {
                    approved_handoffs: preview.required_handoffs.clone(),
                    preview: Box::new(preview),
                },
            )
            .unwrap();
        assert!(matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Created { .. })
        ));
        state
    }

    #[test]
    fn battle_group_envelope_rejects_invalid_bounds_and_ownership_before_exposing_state() {
        let state = fixture();
        let original = FrozenSimulation::capture(&state).unwrap();
        for corruption in 0..8 {
            let mut invalid = original.clone();
            let binding = invalid.battle_group_binding.as_mut().unwrap();
            let group = binding.records.get_mut(&BattleGroupId::new(1)).unwrap();
            match corruption {
                0 => group.name = "\nforged".into(),
                1 => group.id = BattleGroupId::new(2),
                2 => group.loans.push(group.loans[0].clone()),
                3 => group.created_at = SimTick::new(1),
                4 => group.expires_at = Some(SimTick::ZERO),
                5 => group.revision = 0,
                6 => binding.next_id = Some(0),
                7 => group.loans.swap(0, 1),
                _ => unreachable!(),
            }
            assert!(
                invalid.validate().is_err(),
                "bounds corruption {corruption}"
            );
        }
        for corruption in 0..6 {
            let mut invalid = original.clone();
            let group = invalid
                .battle_group_binding
                .as_mut()
                .unwrap()
                .records
                .get_mut(&BattleGroupId::new(1))
                .unwrap();
            match corruption {
                0 => group.loans[0].assignment_sequence += 1,
                1 => group.loans[0].formation = FormationId::new(10002),
                2 => group.faction = FactionId::SideB,
                3 => group.expires_at = Some(SimTick::new(32)),
                4 => group.host = FormationId::new(100),
                5 => group.host = FormationId::new(999_999),
                _ => unreachable!(),
            }
            assert!(
                invalid.restore(state.map().clone()).is_err(),
                "ownership corruption {corruption}"
            );
        }
        let mut later = state;
        later.advance_ticks(2);
        let mut expired = FrozenSimulation::capture(&later).unwrap();
        expired
            .battle_group_binding
            .as_mut()
            .unwrap()
            .records
            .get_mut(&BattleGroupId::new(1))
            .unwrap()
            .expires_at = Some(SimTick::new(1));
        assert!(
            expired.validate().is_err(),
            "a completed saved tick cannot retain an already-expired group"
        );
    }

    #[test]
    fn battle_group_empty_history_retains_ids_and_version_after_dissolve_and_reload() {
        let mut state = fixture();
        let preview = state
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: FactionId::SideA,
                action: BattleGroupAction::Dissolve {
                    group_id: BattleGroupId::new(1),
                },
            })
            .unwrap();
        let result = state
            .apply_faction_command(
                FactionId::SideA,
                &GameCommand::ApplyBattleGroup {
                    approved_handoffs: preview.required_handoffs.clone(),
                    preview: Box::new(preview),
                },
            )
            .unwrap();
        assert!(matches!(
            result,
            CommandResult::BattleGroup(BattleGroupCommandResult::Dissolved { .. })
        ));
        let frozen = FrozenSimulation::capture(&state).unwrap();
        let metadata = SaveMetadata {
            name: "group history".into(),
            scenario: "original".into(),
            map_fingerprint: map_fingerprint(state.map()),
            content_fingerprint: "b".repeat(64),
            player_faction: Some(FactionId::SideA),
            objective_demo: None,
        };
        let bytes = encode_save(&metadata, &frozen).unwrap();
        assert_eq!(
            &bytes[8..12],
            &BATTLE_GROUP_SAVE_FORMAT_VERSION.to_le_bytes()
        );
        let (_, loaded) = decode_save(&bytes).unwrap();
        let mut restored = loaded.restore(state.map().clone()).unwrap();
        assert_eq!(restored.battle_groups.records.len(), 0);
        assert_eq!(restored.battle_groups.next_id, Some(2));
        let preview = restored
            .preview_battle_group(&BattleGroupRequest {
                issuing_faction: FactionId::SideA,
                action: BattleGroupAction::Create {
                    host: FormationId::new(112),
                    name: "New group identity".into(),
                    loan_units: vec![UnitId::new(1001)],
                    duration_ticks: None,
                },
            })
            .unwrap();
        assert_eq!(
            restored
                .apply_faction_command(
                    FactionId::SideA,
                    &GameCommand::ApplyBattleGroup {
                        approved_handoffs: preview.required_handoffs.clone(),
                        preview: Box::new(preview)
                    }
                )
                .unwrap(),
            CommandResult::BattleGroup(BattleGroupCommandResult::Created {
                group_id: BattleGroupId::new(2)
            })
        );
    }
}

#[cfg(test)]
mod logistics_tests {
    use super::*;
    use ech_core::{Elevation, MicroHexTile, TerrainClass};

    fn fixture() -> (GameState, crate::SupplyConfig) {
        let mut map = MicroHexMap::new();
        for coordinate in MicroHexCoord::new(0, 0).checked_within_radius(10).unwrap() {
            map.insert(MicroHexTile::new(
                coordinate,
                TerrainClass::Plains,
                Elevation::new(0),
                true,
            ))
            .unwrap();
        }
        let mut state = crate::build_playable_encounter(map, crate::EncounterRules::default())
            .unwrap()
            .state;
        let config = crate::SupplyConfig::v1(vec![crate::SupplySource {
            id: crate::SupplySourceId::new(2),
            faction: FactionId::SideB,
            location: MicroHexCoord::new(5, -4),
            output_per_cycle: 96,
            range_cost: 40,
        }]);
        state.enable_supply(config.clone()).unwrap();
        state.enable_logistics_commander().unwrap();
        state.advance_ticks(9);
        (state, config)
    }

    #[test]
    fn logistics_envelope_rejects_unsupported_missing_and_forged_completed_authority() {
        let (state, config) = fixture();
        let original = FrozenSimulation::capture(&state).unwrap();
        assert_eq!(
            original
                .clone()
                .restore_with_supply_environment(
                    state.map().clone(),
                    crate::RiverCrossings::default(),
                    config.clone()
                )
                .unwrap_err(),
            SaveError::LogisticsMismatch
        );
        let mut invalid = original.clone();
        invalid.logistics_binding.as_mut().unwrap().version = 99;
        assert!(invalid.validate().is_err());
        let mut invalid = original.clone();
        invalid.supply_binding = None;
        assert_eq!(
            invalid.validate().unwrap_err(),
            SaveError::LogisticsMismatch
        );
        let mut invalid = original.clone();
        invalid
            .logistics_binding
            .as_mut()
            .unwrap()
            .observations
            .values_mut()
            .next()
            .unwrap()
            .last_refill += 1;
        assert!(
            invalid
                .restore_with_logistics_environment(
                    state.map().clone(),
                    crate::RiverCrossings::default(),
                    config.clone()
                )
                .is_err()
        );
        let mut legacy = original.clone();
        legacy.logistics_binding = None;
        assert_eq!(
            legacy
                .restore_with_logistics_environment(
                    state.map().clone(),
                    crate::RiverCrossings::default(),
                    config.clone()
                )
                .unwrap_err(),
            SaveError::LogisticsMismatch
        );
        let restored = original
            .restore_with_logistics_environment(
                state.map().clone(),
                crate::RiverCrossings::default(),
                config,
            )
            .unwrap();
        assert_eq!(
            FrozenSimulation::capture(&restored)
                .unwrap()
                .canonical_bytes()
                .unwrap(),
            FrozenSimulation::capture(&state)
                .unwrap()
                .canonical_bytes()
                .unwrap()
        );
    }
}
