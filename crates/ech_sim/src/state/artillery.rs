//! Physical guns, their current orders and the latest indirect combat evidence.
//! Batteries are establishment records. Only the Battalion occupies a cell.
pub(super) mod allocation;
mod restore;
mod targets;
#[cfg(test)]
mod tests;
use super::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum FireSupportPolicy {
    #[default]
    Automatic,
    Preparation,
    Defensive,
    Priority,
    HoldFire,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ArtilleryPhase {
    Moving,
    Deploying,
    #[default]
    Ready,
    Supporting,
    Recovering,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ArtilleryRecord {
    pub operational_guns: u8,
    pub gun_loss_remainder: u16,
    pub initial_ammunition: u16,
    pub ammunition: u16,
    pub ammunition_spent: u64,
    pub ammunition_resupplied: u64,
    pub supply_spent: u64,
    pub phase: ArtilleryPhase,
    pub until: u64,
    pub policy: FireSupportPolicy,
    pub combat: Option<CombatId>,
    pub pulses: u64,
}

/// The last supported pulse in a particular combat, retained for the battle window.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct FireSupportReport {
    pub attack: u64,
    pub defence: u64,
    pub tick: u64,
}

/// Read-only information for an individual physical Battalion.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArtilleryStatus {
    pub operational_guns: u8,
    pub ammunition: u16,
    pub phase: ArtilleryPhase,
    pub until: u64,
    pub policy: FireSupportPolicy,
    pub combat: Option<CombatId>,
    pub pulses: u64,
    pub assignment: Option<FormationId>,
    pub unavailable: Option<&'static str>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct ArtilleryState {
    pub records: BTreeMap<UnitId, ArtilleryRecord>,
    pub reports: BTreeMap<CombatId, FireSupportReport>,
    // Encoded separately in the V19 envelope to preserve the V18 layout.
    #[serde(skip)]
    pub local: BTreeMap<CombatId, support::CombatSupportReport>,
    #[serde(skip)]
    pub targets: BTreeMap<UnitId, CombatId>,
}

/// Disposable counts of support work, excluded from saves and decisions.
#[derive(Clone, Copy, Debug, Default)]
pub struct ArtilleryWork {
    pub queries: u64,
    pub candidates: u64,
    pub contributions: u64,
    pub range_rebuilds: u64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct ArtilleryIndex {
    pub specialists: bool,
    pub deadlines: BTreeSet<(u64, UnitId)>,
    pub work: ArtilleryWork,
    pub by_cell: BTreeMap<MicroHexCoord, BTreeSet<UnitId>>,
    pub by_unit: BTreeMap<UnitId, Vec<MicroHexCoord>>,
    pub by_combat: BTreeMap<CombatId, BTreeSet<UnitId>>,
    pub selected: BTreeMap<CombatId, BTreeSet<UnitId>>,
}

impl GameState {
    #[must_use]
    pub fn artillery_work(&self) -> ArtilleryWork {
        self.artillery_index.work
    }

    pub(super) fn initialise_artillery(&mut self, id: UnitId) {
        let Some(kind) = self.unit(id).and_then(Unit::battalion_type) else {
            return;
        };
        if let Some(specialist) = kind.support() {
            self.artillery_index.specialists = true;
            self.artillery.records.insert(
                id,
                ArtilleryRecord {
                    operational_guns: specialist.authorised_equipment,
                    ..Default::default()
                },
            );
            return;
        }
        let Some(class) = kind.artillery() else {
            return;
        };
        self.artillery.records.insert(
            id,
            ArtilleryRecord {
                operational_guns: class.authorised_guns,
                initial_ammunition: class.ammunition_capacity,
                ammunition: class.ammunition_capacity,
                ..Default::default()
            },
        );
        self.publish_artillery_range(id);
    }

    #[must_use]
    pub fn artillery_status(&self, id: UnitId) -> Option<ArtilleryStatus> {
        let record = self.artillery.records.get(&id)?;
        let unit = self.unit(id)?;
        let class = unit.battalion_type()?.artillery()?;
        let unavailable = if !unit.is_on_map() {
            Some("Off map")
        } else if record.policy == FireSupportPolicy::HoldFire {
            Some("Hold fire")
        } else if record.operational_guns == 0 {
            Some("No operational guns")
        } else if record.ammunition < class.ammunition_per_pulse {
            Some("Insufficient ammunition")
        } else if self.engagement_for_unit(id).is_some() {
            Some("In direct combat")
        } else if let Some(reason) = self.artillery_crew_block(unit) {
            Some(reason)
        } else {
            match record.phase {
                ArtilleryPhase::Moving => Some("Moving"),
                ArtilleryPhase::Deploying => Some("Deploying"),
                ArtilleryPhase::Recovering => Some("Recovering"),
                _ if record.policy == FireSupportPolicy::Automatic && self.defensive_manual(id) => {
                    Some("Manual order")
                }
                _ => None,
            }
        };
        Some(ArtilleryStatus {
            operational_guns: record.operational_guns,
            ammunition: record.ammunition,
            phase: record.phase,
            until: record.until,
            policy: record.policy,
            combat: record.combat,
            pulses: record.pulses,
            assignment: self.artillery_support_command(id),
            unavailable,
        })
    }

    #[must_use]
    pub fn fire_support_report(&self, id: CombatId) -> Option<&FireSupportReport> {
        self.artillery.reports.get(&id)
    }

    /// Physical candidates only. Membership and readiness are checked on commitment.
    #[must_use]
    pub fn artillery_in_range(&self, target: MicroHexCoord) -> Vec<UnitId> {
        self.artillery_index
            .by_cell
            .get(&target)
            .into_iter()
            .flatten()
            .copied()
            .collect()
    }

    pub(super) fn set_fire_policy(
        &mut self,
        actor: Option<crate::CountryId>,
        id: UnitId,
        policy: FireSupportPolicy,
    ) -> CommandResult {
        if (self.countries.explicit && actor.is_none())
            || actor.is_some_and(|c| self.unit_country(id) != Some(c))
            || !self.unit(id).is_some_and(Unit::is_on_map)
        {
            return CommandResult::FireSupportRejected(
                "Select a live artillery Battalion under your control.".into(),
            );
        }
        if self
            .unit(id)
            .and_then(Unit::battalion_type)
            .and_then(crate::BattalionType::artillery)
            .is_none()
        {
            return CommandResult::FireSupportRejected("Indirect fire requires artillery.".into());
        }
        let Some(record) = self.artillery.records.get_mut(&id) else {
            return CommandResult::FireSupportRejected("This unit has no artillery.".into());
        };
        if record.policy != policy {
            record.policy = policy;
            self.artillery_recovery(id);
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        }
        self.clear_fire_target(id);
        CommandResult::FireSupportPolicySet {
            unit_id: id,
            policy,
        }
    }
}
