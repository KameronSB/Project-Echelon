//! Retained, formation-owned defensive intent and local response history.
use std::collections::{BTreeMap, BTreeSet};

use ech_core::MicroHexCoord;
use serde::{Deserialize, Serialize};

use crate::{
    FactionId, FormationId, FrontComponentId, FrontLineOrderId, OffensivePlanId, OffensivePosture,
    OffensiveReservePolicy, UnitId,
};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensivePosture {
    Conservative,
    #[default]
    Balanced,
    Active,
}

/// Simulation-owned, versioned tuning. Percentages refer to combat power.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DefensiveRules {
    pub version: u16,
    pub pressure_percent: u64,
    /// Minimum observed stack two steps from a committed defensive position.
    pub approach_minimum_stack: usize,
    pub critical_percent: u64,
    pub quiet_ticks: u64,
    pub manual_retention_ticks: u64,
    pub loss_memory_ticks: u64,
    pub response_radius: u32,
    pub route_horizon_ticks: u32,
    pub candidate_limit: usize,
    pub reserve_staging_radius: u32,
    pub reserve_acceptable_distance: u64,
    pub reserve_staging_route_ticks: u32,
    pub counterattack_ratio_percent: u64,
    pub continuity_radius: u32,
    pub fallback_maximum_cells: usize,
    pub fallback_route_ticks: u64,
}

impl DefensivePosture {
    pub const fn offensive_posture(self) -> OffensivePosture {
        match self {
            Self::Conservative => OffensivePosture::Cautious,
            Self::Balanced => OffensivePosture::Balanced,
            Self::Active => OffensivePosture::Aggressive,
        }
    }

    pub const fn rules(self) -> DefensiveRules {
        DefensiveRules {
            version: 6,
            pressure_percent: 150,
            approach_minimum_stack: 2,
            critical_percent: 250,
            quiet_ticks: 12,
            manual_retention_ticks: 12,
            loss_memory_ticks: 48,
            response_radius: 4,
            route_horizon_ticks: 32,
            candidate_limit: 4,
            reserve_staging_radius: 3,
            reserve_acceptable_distance: 4,
            reserve_staging_route_ticks: 128,
            continuity_radius: 3,
            fallback_maximum_cells: 64,
            fallback_route_ticks: 128,
            counterattack_ratio_percent: match self {
                Self::Conservative => 200,
                Self::Balanced => 150,
                Self::Active => 120,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DefensiveIntent {
    #[serde(default = "legacy_defensive_policy")]
    pub policy: DefensivePolicy,
    pub posture: DefensivePosture,
    /// Reuses the operational policy vocabulary; selection here uses power,
    /// coverage and a target band, rather than the offensive count allocator.
    pub reserve_policy: OffensiveReservePolicy,
    pub counterattacks: bool,
}

impl Default for DefensiveIntent {
    fn default() -> Self {
        Self {
            policy: DefensivePolicy::PreserveLine,
            posture: DefensivePosture::Balanced,
            reserve_policy: OffensiveReservePolicy::Auto,
            counterattacks: true,
        }
    }
}

/// Operational intent, never a combat modifier or logistical rule.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensivePolicy {
    Hold,
    #[default]
    PreserveLine,
    /// Explicit permission for bounded local withdrawal after sustained risk.
    AllowLocalWithdrawal,
}

/// A retained local geometric observation; this says nothing about supply.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct ContinuityRisk {
    pub anchor: MicroHexCoord,
    pub component: FrontComponentId,
    pub severity: DefensiveSeverity,
    pub friendly_neighbours: usize,
    pub hostile_shoulders: usize,
    pub rear_connection: bool,
    pub started_at: u64,
    pub quiet_since: Option<u64>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
pub enum DefensiveSeverity {
    Watch,
    Serious,
    Critical,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensiveThreatKind {
    Continuity,
    Pressure,
    CoverageGap,
    Depleted,
    Penetration,
    /// A nearby concentration observed before direct contact.
    Approach,
}

/// Identity is the source order plus this retained local anchor. Elastic
/// migration updates component affinity, never the threat-lifetime reference.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DefensiveThreat {
    pub started_at: u64,
    pub anchor: MicroHexCoord,
    pub component: FrontComponentId,
    pub kind: DefensiveThreatKind,
    pub severity: DefensiveSeverity,
    pub friendly_power: u64,
    /// Local attack power at contact. For an Approach this is instead
    /// the strongest observed stack's defence power, with no attack implied.
    pub enemy_power: u64,
    pub recent_losses: usize,
    pub peak_depth: u64,
    pub quiet_since: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DefensiveReserve {
    pub unit: UnitId,
    pub component: FrontComponentId,
    pub anchor: MicroHexCoord,
    pub destination: Option<MicroHexCoord>,
}

/// Retained reason automatic rear staging cannot currently take a participant.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RearStagingHold {
    ProtectedOrder,
    Recovery,
    Commitment,
    Authority,
    Replacement,
    Reintegration,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensiveResponseKind {
    Reinforce,
    Relief,
    EmergencyPlug,
    Counterattack,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensiveResponseStatus {
    Moving,
    Committed,
    Satisfied,
    Failed,
    Cancelled,
}

/// Monotonic response identity is scoped to its source frontline.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DefensiveResponse {
    pub relieved_unit: Option<UnitId>,
    pub threat_started_at: u64,
    pub id: u64,
    pub threat: MicroHexCoord,
    pub component: FrontComponentId,
    pub kind: DefensiveResponseKind,
    pub target: MicroHexCoord,
    pub units: BTreeSet<UnitId>,
    pub status: DefensiveResponseStatus,
    pub offensive_plan: Option<OffensivePlanId>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensiveCounterattackReason {
    CriticalCoverage,
    Disabled,
    ExistingOffensivePlan,
    NoLocalOpportunity,
    InsufficientOdds,
    Issued,
}

/// Authoritative operational state, including retry timers and control leases.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DefensiveOperation {
    #[serde(default)]
    pub coverage_assignments: BTreeMap<UnitId, crate::CoverageAssignment>,
    #[serde(default)]
    pub gap_reserve_units: BTreeSet<UnitId>,
    #[serde(default, with = "ordered_pairs")]
    pub continuity: BTreeMap<MicroHexCoord, ContinuityRisk>,
    #[serde(default)]
    pub conflict: Option<DefensiveConflict>,
    pub source: FrontLineOrderId,
    pub owner: FormationId,
    pub faction: FactionId,
    pub intent: DefensiveIntent,
    /// Explicit admission snapshot. Later attachments require disable/enable.
    pub participants: BTreeSet<UnitId>,
    pub reserves: BTreeMap<UnitId, DefensiveReserve>,
    /// Automated rear support beyond the selected reserve-power target.
    #[serde(default)]
    pub surplus: BTreeMap<UnitId, DefensiveReserve>,
    #[serde(default)]
    pub rear_holds: BTreeMap<UnitId, RearStagingHold>,
    #[serde(with = "ordered_pairs")]
    pub threats: BTreeMap<MicroHexCoord, DefensiveThreat>,
    pub responses: BTreeMap<u64, DefensiveResponse>,
    pub(crate) active_responses: BTreeSet<u64>,
    pub(crate) missions: BTreeMap<UnitId, u64>,
    #[serde(with = "ordered_pairs")]
    pub(crate) response_counts: BTreeMap<(MicroHexCoord, u64), usize>,
    pub reserve_target_power: u64,
    pub reserve_available_power: u64,
    pub counterattack_reason: DefensiveCounterattackReason,
    pub suspended: bool,
    pub revision: u64,
    pub(crate) next_response: u64,
    pub(crate) manual_units: BTreeSet<UnitId>,
    pub(crate) retained_until: BTreeMap<UnitId, u64>,
    #[serde(with = "ordered_pairs")]
    pub(crate) losses: BTreeMap<MicroHexCoord, u64>,
    pub(crate) replenish_after: u64,
    pub(crate) last_inputs: Option<DefensiveInputs>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensiveConflict {
    PlayerOffensivePlan,
    FallbackResponsibility,
    SourceUnresolved,
}

/// Exact consumed observations for focused retry suppression, retained as
/// authority. Timed hysteresis is scheduled separately from battlefield input.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DefensiveInputs {
    #[serde(default)]
    pub objective_revision: Option<(u64, crate::FrontLineObjectivePhase)>,
    #[serde(default)]
    pub formation_reserves: Vec<(FormationId, u64)>,
    #[serde(default)]
    pub deployment_revision: u64,
    pub losses: Vec<(MicroHexCoord, u64)>,
    pub intent: DefensiveIntent,
    pub generation: u64,
    pub responsibility_revision: u64,
    pub movement_rule_revision: u64,
    pub cells: Vec<(MicroHexCoord, Option<crate::TerritorialControl>)>,
    pub units: Vec<DefensiveUnitInput>,
    pub members: Vec<UnitId>,
    pub orders: Vec<DefensiveOrderInput>,
    pub offensive_revision: Option<u64>,
    #[serde(default)]
    pub fallback_revision: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DefensiveUnitInput {
    pub id: UnitId,
    pub faction: FactionId,
    pub position: MicroHexCoord,
    pub movement_profile: crate::MovementProfile,
    pub organised: bool,
    pub organisation: u16,
    pub maximum_organisation: u16,
    pub attack_power: u32,
    pub defence_power: u32,
    pub manual: bool,
    pub engagement: Option<crate::CombatId>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DefensiveOrderInput {
    pub unit: UnitId,
    pub assigned: Option<FrontLineOrderId>,
    pub movement: Option<(u64, crate::OrderStatus, crate::MovementPlanSource)>,
    pub intent: Option<(u64, crate::DestinationIntentStatus)>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum DefensiveCommandResult {
    Updated(FrontLineOrderId),
    Disabled(FrontLineOrderId),
    Rejected(crate::OffensivePlanRejection),
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DefensiveOperations {
    pub records: BTreeMap<FrontLineOrderId, DefensiveOperation>,
    pub pending: BTreeSet<FrontLineOrderId>,
    #[serde(with = "ordered_pairs")]
    pub watched: BTreeMap<MicroHexCoord, BTreeSet<FrontLineOrderId>>,
    pub coordinates: BTreeMap<FrontLineOrderId, BTreeSet<MicroHexCoord>>,
    pub due: BTreeMap<u64, BTreeSet<FrontLineOrderId>>,
}

/// Coordinate keys serialize as ordered pairs, including in JSON snapshots.
pub(crate) mod ordered_pairs {
    use super::*;
    pub fn serialize<K: Serialize, V: Serialize, S: serde::Serializer>(
        map: &BTreeMap<K, V>,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        map.iter().collect::<Vec<_>>().serialize(serializer)
    }
    pub fn deserialize<
        'de,
        K: Deserialize<'de> + Ord,
        V: Deserialize<'de>,
        D: serde::Deserializer<'de>,
    >(
        deserializer: D,
    ) -> Result<BTreeMap<K, V>, D::Error> {
        let pairs = Vec::<(K, V)>::deserialize(deserializer)?;
        let mut map = BTreeMap::new();
        for (key, value) in pairs {
            if map.insert(key, value).is_some() {
                return Err(serde::de::Error::custom("duplicate defensive key"));
            }
        }
        Ok(map)
    }
}

fn legacy_defensive_policy() -> DefensivePolicy {
    DefensivePolicy::Hold
}
