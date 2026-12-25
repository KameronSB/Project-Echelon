//! The V18 envelope preserves the material ledger, phase deadlines and
//! commitments. The reverse range and readiness indexes are reconstructed.
use super::*;

impl GameState {
    pub(crate) fn has_artillery(&self) -> bool {
        !self.artillery.records.is_empty()
            || self.units().any(|u| {
                u.combat_profile_id() == crate::CombatProfileId::ArtilleryRegimentHeadquarters
            })
    }

    pub(crate) fn validate_artillery_records(&self) -> Result<(), String> {
        let now = self.clock.elapsed().value();
        let mut count = 0usize;
        for unit in self.units() {
            if let Some(spec) = unit
                .battalion_type()
                .and_then(crate::BattalionType::support)
            {
                count += 1;
                self.validate_specialist(unit, spec, now)?;
                continue;
            }
            let Some(class) = unit
                .battalion_type()
                .and_then(crate::BattalionType::artillery)
            else {
                continue;
            };
            count += 1;
            let id = unit.id();
            let record = self
                .artillery
                .records
                .get(&id)
                .ok_or("missing artillery inventory")?;
            let moving = self.order(id).is_some_and(|o| o.status().is_active());
            let delay = match record.phase {
                ArtilleryPhase::Deploying => class.deployment_ticks,
                ArtilleryPhase::Recovering => class.recovery_ticks,
                _ => 0,
            };
            if record.operational_guns > class.authorised_guns
                || record.gun_loss_remainder >= 100
                || record.initial_ammunition > class.ammunition_capacity
                || record.ammunition > class.ammunition_capacity
                || record.ammunition_resupplied != record.supply_spent
                || record
                    .pulses
                    .checked_mul(u64::from(class.ammunition_per_pulse))
                    != Some(record.ammunition_spent)
                || record
                    .ammunition_spent
                    .checked_add(u64::from(record.ammunition))
                    .is_none_or(|total| {
                        record
                            .ammunition_resupplied
                            .checked_add(u64::from(record.initial_ammunition))
                            != Some(total)
                    })
                || record.pulses > now
                || (record.phase == ArtilleryPhase::Moving) != moving
                || (record.phase == ArtilleryPhase::Supporting) != record.combat.is_some()
                || (delay == 0 && record.until != 0)
                || (delay > 0 && (record.until <= now || record.until > now.saturating_add(delay)))
                || (!unit.is_on_map()
                    && (record.operational_guns != 0 || record.phase != ArtilleryPhase::Ready))
            {
                return Err(format!("invalid artillery ledger or deadline for {id}"));
            }
            if let Some(combat) = record.combat
                && (self
                    .combat(combat)
                    .is_none_or(|c| c.status() != CombatStatus::Active)
                    || record.pulses == 0
                    || !self.artillery.reports.contains_key(&combat)
                    || matches!(
                        record.policy,
                        FireSupportPolicy::HoldFire | FireSupportPolicy::Preparation
                    ))
            {
                return Err(format!("invalid artillery commitment for {id}"));
            }
        }
        self.validate_support_reports(now)?;
        if count != self.artillery.records.len()
            || self.artillery.reports.iter().any(|(&id, r)| {
                self.combat(id)
                    .is_none_or(|c| r.tick < c.started_at().value())
                    || r.tick > now
                    || (r.attack == 0 && r.defence == 0)
            })
        {
            return Err(
                "artillery records do not match the physical roster or battle history".into(),
            );
        }
        Ok(())
    }

    pub(crate) fn restore_artillery_indexes(&mut self) -> Result<(), String> {
        self.artillery_index = Default::default();
        self.artillery_index.specialists = self.uses_combat_support();
        for id in self.artillery.records.keys().copied().collect::<Vec<_>>() {
            let Some(&record) = self.artillery.records.get(&id) else {
                continue;
            };
            if record.phase != ArtilleryPhase::Moving {
                self.publish_artillery_range(id);
            }
            if record.until > 0 {
                self.artillery_index.deadlines.insert((record.until, id));
            }
            if let Some(combat) = record.combat {
                let battle = self.combat(combat).ok_or("artillery combat missing")?;
                let participants: Vec<_> = battle
                    .active_attackers()
                    .chain(battle.active_defenders())
                    .map(CombatParticipant::unit_id)
                    .collect();
                if self.engagement_for_unit(id).is_some()
                    || (record.policy == FireSupportPolicy::Automatic && self.has_player_order(id))
                    || !self
                        .artillery_index
                        .by_cell
                        .get(&battle.target())
                        .is_some_and(|c| c.contains(&id))
                    || !self.artillery_supports(id, &participants)
                {
                    return Err("ineligible or out-of-range artillery commitment".into());
                }
                self.artillery_index
                    .by_combat
                    .entry(combat)
                    .or_default()
                    .insert(id);
            }
        }
        self.restore_fire_targets()?;
        self.artillery_index.work = Default::default();
        Ok(())
    }
}
