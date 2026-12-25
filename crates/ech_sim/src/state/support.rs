//! Local specialists share the physical equipment, setup and deadline ledger
//! with artillery. A local duty is consumed at the actual edge or pulse.
//! Re-evaluating a preview, a camera view or a command estimate is read-only.
use super::*;
use crate::{ArtilleryPhase, BattalionType, FireSupportPolicy, SupportDefinition};
use serde::{Deserialize, Serialize};

/// Physical readiness of one specialist. An independent reserve may be ready
/// without a recipient. Assignment is a separate command decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SupportStatus {
    pub operational_equipment: u8,
    pub phase: ArtilleryPhase,
    pub until: u64,
    pub assignment: Option<FormationId>,
    pub unavailable: Option<&'static str>,
    pub duties: u64,
    pub capacity: u16,
}

/// The most recent exchange, including pulses with no eligible specialists.
/// AT is the amount subtracted from the opposing armoured attack.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct CombatSupportReport {
    pub tick: u64,
    pub attacker_at: u32,
    pub defender_at: u32,
    pub prepared_defence: u32,
    pub attacker_specialist: Option<UnitId>,
    pub defender_specialist: Option<UnitId>,
    pub engineer: Option<UnitId>,
}

impl GameState {
    // Runtime work uses a derived bit. Frozen states have no indexes, so the
    // save boundary checks physical identities including removed units.
    pub(super) fn has_specialists(&self) -> bool {
        self.artillery_index.specialists
    }

    // Both commitment and release affect the existing local estimate even
    // when the physical location and combat power have not changed.
    pub(super) fn wake_specialist_observers(&mut self, id: UnitId) {
        if self.has_specialists()
            && let Some(unit) = self.unit(id)
            && unit
                .battalion_type()
                .and_then(BattalionType::support)
                .is_some()
        {
            self.wake_offensives_at(&[unit.position()]);
        }
    }

    pub(crate) fn uses_combat_support(&self) -> bool {
        self.units().any(|u| {
            u.battalion_type()
                .and_then(BattalionType::support)
                .is_some()
        })
    }

    #[must_use]
    pub fn combat_support_report(&self, id: CombatId) -> Option<&CombatSupportReport> {
        self.artillery.local.get(&id)
    }

    #[must_use]
    pub fn support_status(&self, id: UnitId) -> Option<SupportStatus> {
        let unit = self.unit(id)?;
        unit.battalion_type()?.support()?;
        let record = self.artillery.records.get(&id)?;
        let unavailable = if !unit.is_on_map() {
            Some("Off map")
        } else if record.operational_guns == 0 {
            Some("No equipment")
        } else if let Some(reason) = self.artillery_crew_block(unit) {
            Some(reason)
        } else {
            match record.phase {
                ArtilleryPhase::Moving => Some("Moving"),
                ArtilleryPhase::Deploying => Some("Deploying"),
                ArtilleryPhase::Recovering => Some("Recovering"),
                ArtilleryPhase::Supporting => Some("Committed"),
                _ if self.engagement_for_unit(id).is_some() => Some("In direct combat"),
                _ if self.defensive_manual(id) => Some("Manual order"),
                _ if self.coherent_reserve_holds(id) || self.mission_owns_unit(id) => {
                    Some("Assigned duty")
                }
                _ => None,
            }
        };
        Some(SupportStatus {
            operational_equipment: record.operational_guns,
            phase: record.phase,
            until: record.until,
            assignment: self.support_command(id),
            unavailable,
            duties: record.pulses,
            capacity: if unavailable.is_some() {
                0
            } else {
                self.support_capacity(id)
            },
        })
    }

    /// Full precision until the final rounding. An engaged AT unit can use
    /// its own equipment but cannot provide another formation a support slot.
    pub(super) fn support_capacity(&self, id: UnitId) -> u16 {
        let Some(unit) = self.unit(id).filter(|u| u.is_on_map()) else {
            return 0;
        };
        let Some(class) = unit.battalion_type().and_then(BattalionType::support) else {
            return 0;
        };
        let Some(record) = self.artillery.records.get(&id) else {
            return 0;
        };
        if record.phase != ArtilleryPhase::Ready || self.artillery_crew_block(unit).is_some() {
            return 0;
        }
        let rating = class
            .anti_tank
            .max(class.engineering)
            .max(class.air_defence);
        let crew = unit
            .combat_staffing_basis_points()
            .map(u32::from)
            .unwrap_or_else(|| {
                u32::from(unit.strength().value()) * 10_000
                    / u32::from(unit.maximum_strength().value()).max(1)
            });
        let numerator = u128::from(rating)
            * u128::from(record.operational_guns)
            * u128::from(crew)
            * u128::from(unit.organisation().value())
            * u128::from(self.supply.modifiers(unit).0);
        let denominator = u128::from(class.authorised_equipment)
            * u128::from(unit.maximum_organisation().value())
            * 10_000
            * 10_000;
        numerator
            .div_ceil(denominator.max(1))
            .min(u128::from(rating)) as u16
    }

    pub(super) fn spend_support_duty(&mut self, id: UnitId) {
        let Some(spec) = self
            .unit(id)
            .and_then(Unit::battalion_type)
            .and_then(BattalionType::support)
        else {
            return;
        };
        let Some(record) = self.artillery.records.get_mut(&id) else {
            return;
        };
        if record.phase == ArtilleryPhase::Ready && spec.air_defence == 0 {
            record.pulses = record.pulses.saturating_add(1);
            self.set_artillery_phase(id, ArtilleryPhase::Recovering, spec.recovery_ticks);
        }
    }

    pub(super) fn local_support_pulse(
        &mut self,
        combat: &ActiveCombat,
        attackers: &[UnitId],
        defenders: &[UnitId],
        changed: &mut Vec<UnitId>,
    ) -> CombatSupportReport {
        if !self.has_specialists() && !self.equipment_enabled() {
            return CombatSupportReport::default();
        }
        let target = combat.target();
        let (attacker_at, attacker_specialist) = self.anti_tank_pulse(target, attackers, defenders);
        let (defender_at, defender_specialist) = self.anti_tank_pulse(target, defenders, attackers);
        let (prepared_defence, engineer) = self.prepared_defence(target, defenders);
        if let Some(source) = engineer {
            self.spend_support_duty(source);
        }
        changed.extend(
            [attacker_specialist, defender_specialist, engineer]
                .into_iter()
                .flatten(),
        );
        let report = CombatSupportReport {
            tick: self.clock.elapsed().value(),
            attacker_at,
            defender_at,
            prepared_defence,
            attacker_specialist,
            defender_specialist,
            engineer,
        };
        // Only a V19 support roster persists local specialist reports.
        // Organic companies on other equipment rosters still modify combat.
        if self.has_specialists() {
            self.artillery.local.insert(combat.id(), report);
        }
        report
    }

    pub(super) fn validate_specialist(
        &self,
        unit: &Unit,
        spec: &SupportDefinition,
        now: u64,
    ) -> Result<(), String> {
        let id = unit.id();
        let r = self
            .artillery
            .records
            .get(&id)
            .ok_or("missing specialist equipment")?;
        let delay = match r.phase {
            ArtilleryPhase::Deploying => spec.deployment_ticks,
            ArtilleryPhase::Recovering => spec.recovery_ticks,
            _ => 0,
        };
        // A whole point of strength loss adds exactly one establishment
        // to this numerator. Once depleted, no fractional loss is carried.
        let losses = u32::from(spec.authorised_equipment.saturating_sub(r.operational_guns))
            * u32::from(unit.maximum_strength().value())
            + u32::from(r.gun_loss_remainder);
        if r.operational_guns > spec.authorised_equipment
            // With replacements, missing guns no longer encode cumulative
            // loss. The equipment ledger validates the reachable residue,
            // holdings and country balance separately.
            || (!self.equipment_enabled() && r.operational_guns > 0
                && !losses.is_multiple_of(u32::from(spec.authorised_equipment)))
            || r.gun_loss_remainder >= unit.maximum_strength().value()
            || (!self.equipment_enabled() && r.operational_guns == 0 && r.gun_loss_remainder != 0)
            || r.policy != FireSupportPolicy::Automatic
            || r.combat.is_some()
            || r.initial_ammunition != 0
            || r.ammunition != 0
            || r.ammunition_resupplied != 0
            || r.ammunition_spent != 0
            || r.supply_spent != 0
            || r.pulses > now
            || (spec.air_defence > 0 && r.pulses != 0)
            || r.phase == ArtilleryPhase::Supporting
            || (r.phase == ArtilleryPhase::Recovering && r.pulses == 0)
            || (r.phase == ArtilleryPhase::Moving)
                != self.order(id).is_some_and(|o| o.status().is_active())
            || (delay == 0 && r.until != 0)
            || (delay > 0 && (r.until <= now || r.until > now.saturating_add(delay)))
            || (!unit.is_on_map() && (r.operational_guns != 0 || r.phase != ArtilleryPhase::Ready))
        {
            return Err(format!("invalid specialist inventory or deadline for {id}"));
        }
        Ok(())
    }

    pub(super) fn validate_support_reports(&self, now: u64) -> Result<(), String> {
        use super::{combat_support::ORGANIC_AT_LIMIT, engineering::PREPARED_DEFENCE_POINTS};
        let mut used = std::collections::BTreeSet::new();
        for (&id, report) in &self.artillery.local {
            let combat = self.combat(id).ok_or("specialist report without combat")?;
            let mut valid =
                |provider: Option<UnitId>, side: FactionId, value: u32, engineer: bool| {
                    let Some(source) = provider else {
                        return value <= if engineer { 0 } else { ORGANIC_AT_LIMIT };
                    };
                    value > 0
                        && used.insert((report.tick, source))
                        && self.unit(source).is_some_and(|u| {
                            u.faction() == side
                                && u.battalion_type()
                                    .and_then(BattalionType::support)
                                    .is_some_and(|s| {
                                        if engineer {
                                            s.engineering > 0 && value <= PREPARED_DEFENCE_POINTS
                                        } else {
                                            s.anti_tank > 0
                                                && value
                                                    <= ORGANIC_AT_LIMIT + u32::from(s.anti_tank)
                                        }
                                    })
                        })
                        && self
                            .artillery
                            .records
                            .get(&source)
                            .is_some_and(|r| r.pulses > 0)
                };
            if report.tick <= combat.started_at().value()
                || report.tick > now
                || !valid(
                    report.attacker_specialist,
                    combat.attacking_faction(),
                    report.attacker_at,
                    false,
                )
                || !valid(
                    report.defender_specialist,
                    combat.defending_faction(),
                    report.defender_at,
                    false,
                )
                || !valid(
                    report.engineer,
                    combat.defending_faction(),
                    report.prepared_defence,
                    true,
                )
            {
                return Err(format!("invalid specialist report for {id:?}"));
            }
        }
        Ok(())
    }
}
