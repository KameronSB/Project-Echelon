//! Indirect support is a finite contribution to an existing pulse. A
//! commitment never becomes a direct participant, attacker axis or occupier.
use super::*;

/// V1 policy constants. These are separate from direct combat profiles.
pub(in crate::state) const MAX_SOURCES_PER_SIDE: usize = 2;
pub(in crate::state) const PREPARATION_PERCENT: u32 = 125;

impl GameState {
    pub(in crate::state) fn clear_artillery_range(&mut self, id: UnitId) {
        let Some(cells) = self.artillery_index.by_unit.remove(&id) else {
            return;
        };
        for cell in cells {
            if let Some(group) = self.artillery_index.by_cell.get_mut(&cell) {
                group.remove(&id);
                if group.is_empty() {
                    self.artillery_index.by_cell.remove(&cell);
                }
            }
        }
    }

    pub(in crate::state) fn publish_artillery_range(&mut self, id: UnitId) {
        if self.artillery_index.by_unit.contains_key(&id) {
            return;
        }
        let Some(unit) = self.unit(id).filter(|u| u.is_on_map()) else {
            return;
        };
        let Some(class) = unit
            .battalion_type()
            .and_then(crate::BattalionType::artillery)
        else {
            return;
        };
        let cells = self
            .map
            .cells_within_metres(unit.position(), class.range_metres);
        for &cell in &cells {
            self.artillery_index
                .by_cell
                .entry(cell)
                .or_default()
                .insert(id);
        }
        self.artillery_index.by_unit.insert(id, cells);
        let work = &mut self.artillery_index.work;
        work.range_rebuilds = work.range_rebuilds.saturating_add(1);
    }

    pub(in crate::state) fn artillery_order_changed(&mut self, id: UnitId) {
        if self.artillery.records.is_empty() || !self.artillery.records.contains_key(&id) {
            return;
        }
        self.synchronize_artillery_movement(id);
        if self.active_movement_order_ids.contains(&id) {
            self.clear_artillery_range(id);
        } else {
            self.publish_artillery_range(id);
        }
    }

    pub(in crate::state) fn remove_artillery(&mut self, id: UnitId) {
        self.clear_fire_target(id);
        let Some(record) = self.artillery.records.get_mut(&id) else {
            return;
        };
        let combat = record.combat.take();
        self.artillery_index.deadlines.remove(&(record.until, id));
        record.until = 0;
        record.phase = ArtilleryPhase::Ready;
        record.operational_guns = 0;
        if self.artillery_index.specialists
            && self
                .units
                .get(&id)
                .and_then(Unit::battalion_type)
                .and_then(crate::BattalionType::support)
                .is_some()
        {
            record.gun_loss_remainder = 0;
        }
        if let Some(combat) = combat {
            self.unlink_fire_support(combat, id);
        }
        self.clear_artillery_range(id);
    }

    pub(in crate::state) fn unlink_fire_support(&mut self, combat: CombatId, id: UnitId) {
        if let Some(ids) = self.artillery_index.by_combat.get_mut(&combat) {
            ids.remove(&id);
            if ids.is_empty() {
                self.artillery_index.by_combat.remove(&combat);
            }
        }
    }

    pub(in crate::state) fn release_fire_support(&mut self, combat: CombatId) {
        if let Some(ids) = self.artillery_index.selected.remove(&combat) {
            for id in ids {
                self.clear_fire_target(id);
            }
        }
        if let Some(units) = self.artillery_index.by_combat.remove(&combat) {
            for id in units {
                self.artillery_recovery(id);
            }
        }
    }

    /// Recheck only actual commitments at a command or membership boundary.
    /// A loan expiry cannot extend the host's fire mission.
    pub(in crate::state) fn refresh_fire_support_membership(&mut self) {
        for id in self
            .artillery_index
            .selected
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            self.refresh_selected_guns(id);
        }
        for combat in self
            .artillery_index
            .by_combat
            .keys()
            .copied()
            .collect::<Vec<_>>()
        {
            self.refresh_fire_support_for_combat(combat);
        }
    }

    /// A partial rout or withdrawal can leave a live battle without any
    /// active Battalion belonging to a particular gun's supported command.
    pub(in crate::state) fn refresh_fire_support_for_combat(&mut self, combat: CombatId) {
        self.refresh_selected_guns(combat);
        let Some(ids) = self.artillery_index.by_combat.get(&combat) else {
            return;
        };
        let Some(active) = self.combat(combat) else {
            self.release_fire_support(combat);
            return;
        };
        let participants: Vec<_> = active
            .active_attackers()
            .chain(active.active_defenders())
            .map(CombatParticipant::unit_id)
            .collect();
        let release: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&id| !self.artillery_supports(id, &participants))
            .collect();
        for id in release {
            self.artillery_recovery(id);
        }
    }

    /// Preparation is restricted to the opening offensive pulse. Priority
    /// units get first claim on the finite slots, then continuing missions,
    /// then automatic support. Simultaneous targets resolve by stable CombatId.
    pub(in crate::state) fn support_combat_pulse(
        &mut self,
        combat: &ActiveCombat,
        attackers: &[UnitId],
        defenders: &[UnitId],
    ) -> (u32, u32, Vec<UnitId>) {
        if self.artillery.records.is_empty() {
            return (0, 0, Vec::new());
        }
        let id = combat.id();
        let tick = self.clock.elapsed().value();
        let opening = tick
            <= combat
                .started_at()
                .value()
                .saturating_add(self.combat_rules.pulse_interval_ticks);
        let candidates = self.artillery_in_range(combat.target());
        let work = &mut self.artillery_index.work;
        work.queries = work.queries.saturating_add(1);
        work.candidates = work.candidates.saturating_add(candidates.len() as u64);
        let mut eligible = Vec::new();
        for gun in candidates {
            let Some(status) = self.artillery_status(gun) else {
                continue;
            };
            let target = self.artillery_target(gun);
            if target.is_some_and(|other| other != id)
                || status.unavailable.is_some()
                || status.combat.is_some_and(|other| other != id)
                || self.coherent_reserve_holds(gun)
                || self.mission_owns_unit(gun)
            {
                continue;
            }
            let attacking = self.artillery_supports(gun, attackers);
            if !attacking && !self.artillery_supports(gun, defenders) {
                continue;
            }
            let mut power = self.artillery_attack_value(gun);
            if power == 0 {
                continue;
            }
            let priority = match status.policy {
                FireSupportPolicy::HoldFire => continue,
                FireSupportPolicy::Defensive if attacking => continue,
                FireSupportPolicy::Preparation if !opening || !attacking => continue,
                FireSupportPolicy::Priority => 0,
                FireSupportPolicy::Preparation => {
                    power = power.saturating_mul(PREPARATION_PERCENT).div_ceil(100);
                    1
                }
                _ if status.combat == Some(id) => 2,
                _ => 3,
            };
            eligible.push((
                (target.is_none(), priority),
                gun,
                usize::from(!attacking),
                power,
                status.policy,
            ));
        }
        eligible.sort_unstable_by_key(|&(priority, gun, ..)| (priority, gun));
        let mut remaining = [MAX_SOURCES_PER_SIDE; 2];
        let mut total = [0u32; 2];
        let mut changed = Vec::new();
        let mut previous = self
            .artillery_index
            .by_combat
            .remove(&id)
            .unwrap_or_default();
        for (_, gun, side, power, policy) in eligible {
            if remaining[side] == 0 || !self.spend_artillery_ammunition(gun) {
                continue;
            }
            let Some(record) = self.artillery.records.get_mut(&gun) else {
                continue;
            };
            remaining[side] -= 1;
            total[side] = total[side].saturating_add(power);
            previous.remove(&gun);
            record.pulses = record.pulses.saturating_add(1);
            record.phase = ArtilleryPhase::Supporting;
            record.combat = Some(id);
            let work = &mut self.artillery_index.work;
            work.contributions = work.contributions.saturating_add(1);
            changed.push(gun);
            if policy == FireSupportPolicy::Preparation || self.artillery_attack_value(gun) == 0 {
                self.artillery_recovery(gun);
            } else {
                self.artillery_index
                    .by_combat
                    .entry(id)
                    .or_default()
                    .insert(gun);
            }
        }
        for gun in previous {
            self.artillery_recovery(gun);
            changed.push(gun);
        }
        // A request that failed its live pulse checks cannot reserve a
        // slot indefinitely. Only fired and still-committed guns stay pinned.
        if let Some(guns) = self.artillery_index.selected.get(&id) {
            let idle = guns
                .iter()
                .copied()
                .filter(|gun| {
                    self.artillery
                        .records
                        .get(gun)
                        .is_none_or(|r| r.combat != Some(id))
                })
                .collect::<Vec<_>>();
            for gun in idle {
                self.clear_fire_target(gun);
            }
        }
        let [attack, defence] = total;
        if attack > 0 || defence > 0 {
            self.artillery.reports.insert(
                id,
                FireSupportReport {
                    attack: attack.into(),
                    defence: defence.into(),
                    tick,
                },
            );
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
        }
        (attack, defence, changed)
    }
}
