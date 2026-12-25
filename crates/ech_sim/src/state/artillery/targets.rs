//! An explicit target reserves a pulse slot, not a march or a direct attack.
//! It is distinct from an actual contribution. The existing allocator still
//! checks the physical crew, stores and command at every exchange.
use super::*;

impl GameState {
    /// The player's requested battle, including the wait for its next pulse.
    pub fn artillery_target(&self, gun: UnitId) -> Option<CombatId> {
        self.artillery.targets.get(&gun).copied()
    }

    /// Read-only, indexed test shared by marker highlighting and admission.
    pub fn artillery_target_eligibility(
        &self,
        gun: UnitId,
        battle: CombatId,
    ) -> Result<(), &'static str> {
        let combat = self
            .combat(battle)
            .filter(|b| b.status() == CombatStatus::Active)
            .ok_or("Select an active battle marker.")?;
        let status = self
            .artillery_status(gun)
            .ok_or("Select an artillery Battalion.")?;
        if let Some(reason) = status.unavailable {
            return Err(reason);
        }
        if status.combat.is_some_and(|id| id != battle) {
            return Err("Already supporting another battle. Change fire policy to release.");
        }
        if !self.artillery_covers(gun, combat.target()) {
            return Err("Battle is outside gun range.");
        }
        if self.coherent_reserve_holds(gun) || self.mission_owns_unit(gun) {
            return Err("Already assigned to a reserve or mission.");
        }
        let side = self.unit(gun).ok_or("Gun unavailable.")?.faction();
        let attacking = combat.attacking_faction() == side;
        if status.policy == FireSupportPolicy::Defensive && attacking {
            return Err("Defensive fire only. Select Auto or Priority.");
        }
        if status.policy == FireSupportPolicy::Preparation
            && (!attacking
                || self.clock.elapsed().value()
                    >= combat
                        .started_at()
                        .value()
                        .saturating_add(self.combat_rules.pulse_interval_ticks))
        {
            return Err("Preparation only serves an opening attack. Select Auto or Priority.");
        }
        if !self.gun_supports_battle(gun, combat) {
            return Err("No active troops under this gun's supporting command.");
        }
        if self.artillery_attack_value(gun) == 0 {
            return Err("No available firepower.");
        }
        if self.artillery_target(gun) != Some(battle)
            && self
                .artillery_index
                .selected
                .get(&battle)
                .into_iter()
                .flatten()
                .filter(|&&id| self.unit(id).is_some_and(|u| u.faction() == side))
                .count()
                >= allocation::MAX_SOURCES_PER_SIDE
        {
            return Err("Both indirect support slots are already assigned.");
        }
        Ok(())
    }

    fn gun_supports_battle(&self, id: UnitId, battle: &ActiveCombat) -> bool {
        battle
            .active_attackers()
            .chain(battle.active_defenders())
            .any(|p| self.artillery_supports(id, &[p.unit_id()]))
    }

    pub(in crate::state) fn assign_artillery(
        &mut self,
        gun: UnitId,
        battle: CombatId,
    ) -> CommandResult {
        if let Err(reason) = self.artillery_target_eligibility(gun, battle) {
            return CommandResult::FireSupportRejected(reason.into());
        }
        if self.artillery_target(gun) != Some(battle) {
            self.clear_fire_target(gun);
            self.artillery.targets.insert(gun, battle);
            self.artillery_index
                .selected
                .entry(battle)
                .or_default()
                .insert(gun);
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        }
        CommandResult::FireSupportAssigned {
            unit_id: gun,
            combat_id: battle,
        }
    }

    pub(in crate::state) fn clear_fire_target(&mut self, gun: UnitId) {
        if let Some(battle) = self.artillery.targets.remove(&gun) {
            if let Some(ids) = self.artillery_index.selected.get_mut(&battle) {
                ids.remove(&gun);
                if ids.is_empty() {
                    self.artillery_index.selected.remove(&battle);
                }
            }
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        }
    }

    pub(super) fn refresh_selected_guns(&mut self, battle: CombatId) {
        let Some(ids) = self.artillery_index.selected.get(&battle) else {
            return;
        };
        let invalid = ids
            .iter()
            .copied()
            .filter(|&gun| {
                self.combat(battle)
                    .is_none_or(|c| !self.gun_supports_battle(gun, c))
            })
            .collect::<Vec<_>>();
        for gun in invalid {
            self.clear_fire_target(gun);
        }
    }

    pub(crate) fn validate_fire_targets(&self) -> Result<(), String> {
        let mut slots = BTreeMap::new();
        for (&gun, &id) in &self.artillery.targets {
            let record = self
                .artillery
                .records
                .get(&gun)
                .ok_or("Unknown targeted gun")?;
            let unit = self.unit(gun).ok_or("Missing targeted gun")?;
            let battle = self.combat(id).ok_or("Missing artillery target")?;
            let attacking = unit.faction() == battle.attacking_faction();
            let count = slots.entry((id, attacking)).or_insert(0usize);
            *count += 1;
            if *count > allocation::MAX_SOURCES_PER_SIDE
                || battle.status() != CombatStatus::Active
                || !unit.is_on_map()
                || unit
                    .battalion_type()
                    .and_then(crate::BattalionType::artillery)
                    .is_none_or(|class| {
                        record.operational_guns == 0
                            || record.ammunition < class.ammunition_per_pulse
                    })
                || record.policy == FireSupportPolicy::HoldFire
                || (attacking && record.policy == FireSupportPolicy::Defensive)
                || (record.policy == FireSupportPolicy::Preparation
                    && (!attacking
                        || self.clock.elapsed().value()
                            >= battle
                                .started_at()
                                .value()
                                .saturating_add(self.combat_rules.pulse_interval_ticks)))
                || !matches!(
                    record.phase,
                    ArtilleryPhase::Ready | ArtilleryPhase::Supporting
                )
                || record.combat.is_some_and(|other| other != id)
            {
                return Err("Invalid explicit artillery target".into());
            }
        }
        Ok(())
    }

    pub(super) fn restore_fire_targets(&mut self) -> Result<(), String> {
        self.validate_fire_targets()?;
        for (&gun, &id) in &self.artillery.targets {
            let battle = self.combat(id).ok_or("Missing artillery target")?;
            if self.engagement_for_unit(gun).is_some()
                || !self.artillery_covers(gun, battle.target())
                || !self.gun_supports_battle(gun, battle)
            {
                return Err("Ineligible artillery target on restore".into());
            }
            self.artillery_index
                .selected
                .entry(id)
                .or_default()
                .insert(gun);
        }
        Ok(())
    }
}
