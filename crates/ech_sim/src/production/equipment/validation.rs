//! Reconcile both live and frozen ledgers without advancing a production batch.
use super::*;
use crate::countries::CountryRegistry;

impl GameState {
    pub(crate) fn validate_equipment_industry(&self) -> Result<(), String> {
        self.validate_industry_binding(&self.countries)
    }

    pub(crate) fn validate_industry_binding(
        &self,
        registry: &CountryRegistry,
    ) -> Result<(), String> {
        if !self.equipment_enabled() {
            return if self.equipment_industry.is_empty() {
                Ok(())
            } else {
                Err("Industry without equipment".into())
            };
        }
        if self.production.is_empty()
            || !self.equipment_industry.keys().eq(self.production.keys())
            || !self.production.keys().eq(registry.entries.keys())
        {
            return Err("Equipment industry country set disagrees with supply".into());
        }
        let now = self.clock().elapsed().value();
        for (&owner, national) in &self.equipment_industry {
            let capacity = registry.entries[&owner].military_factories;
            let supply = &self.production[&owner];
            if national.daily_steel != STEEL
                || national.opening_steel > STEEL
                || national.consumed_steel.checked_add(national.steel)
                    != Some(
                        national
                            .opening_steel
                            .saturating_add((now / DAY).saturating_mul(STEEL)),
                    )
                || national.lines.len() > MAX_LINES
                || supply
                    .assigned
                    .checked_add(national.assigned)
                    .is_none_or(|used| used > capacity)
            {
                return Err("Invalid steel balance or shared factory capacity".into());
            }

            let mut assigned = 0u64;
            let mut pending = 0u128;
            let mut progress = [0u128; FAMILIES];
            let mut completed = [0u128; FAMILIES];
            let mut active_hours = [0u128; FAMILIES];
            for (id, line) in &national.lines {
                let Some(family) = line.model.family() else {
                    return Err("Unknown production model".into());
                };
                if id.0 != owner
                    || id.1 == 0
                    || id.1 > national.serial
                    || line.priority > TOP_PRIORITY
                    || line.started > line.accounted_until
                    || line.accounted_until > now
                    || line.accounted_until < now - now % HOUR
                    || line.productive_hours > now / HOUR - line.started / HOUR
                    || !(START..=FULL / 2).contains(&line.initial_efficiency)
                    || (line.initial_efficiency > START
                        && line.started / HOUR < u64::from(2 * line.initial_efficiency - START))
                    || u64::from(line.efficiency)
                        != (u64::from(line.initial_efficiency) + line.productive_hours)
                            .min(u64::from(FULL))
                    || line.progress >= family.production_cost()
                    || line.shortage > capacity
                    || u64::from(line.last_output) > line.completed
                    || u64::from(line.last_output) > 2 * u64::from(capacity)
                    || line.pending_factory_ticks
                        > HOUR - 1 + line.accounted_until % HOUR * u64::from(capacity)
                {
                    return Err("Invalid equipment line continuation".into());
                }
                assigned += u64::from(line.factories);
                pending += u128::from(line.pending_factory_ticks)
                    + u128::from(now - line.accounted_until) * u128::from(line.factories);
                progress[family as usize] += u128::from(line.progress);
                completed[family as usize] += u128::from(line.completed);
                active_hours[family as usize] += u128::from(line.productive_hours);
            }
            if assigned != u64::from(national.assigned) {
                return Err("Factory commitments disagree with equipment lines".into());
            }
            let mut steel = 0u128;
            let mut hours = 0u128;
            for family in EquipmentFamily::ALL {
                let index = family as usize;
                let work = national.work[index];
                let totals = self.equipment_totals(owner, family);
                let funded = u128::from(work.hours);
                let points = u128::from(work.points);
                if completed[index] > u128::from(totals.produced)
                    || active_hours[index] > funded
                    || national.previous_losses[index] > totals.lost
                    || points < funded * u128::from(START)
                    || points > funded * u128::from(FULL)
                    || points
                        != u128::from(totals.produced) * u128::from(family.production_cost())
                            + progress[index]
                            + u128::from(work.scrapped)
                {
                    return Err(format!(
                        "Invalid national manufacturing balance for {}",
                        family.label()
                    ));
                }
                hours += funded;
                steel += funded * u128::from(family.steel_per_factory());
            }

            // Supply and equipment cannot both claim the same factory-tick.
            let used = u128::from(supply.produced) * u128::from(DAY)
                + u128::from(supply.remainder)
                + (hours * u128::from(HOUR) + pending) * u128::from(supply.rate);
            let available = u128::from(now) * u128::from(capacity) * u128::from(supply.rate);
            if steel != u128::from(national.consumed_steel) || used > available {
                return Err("Invalid lifetime industry commitments".into());
            }
            let due = now > 0 && self.opponent().is_some_and(|ai| ai.country == owner);
            if due
                && national
                    .review
                    .is_none_or(|r| r.tick != now - (now - 1) % review::REVIEW)
                || national.review.is_some_and(|r| {
                    r.tick > now
                        || r.tick % review::REVIEW != 1
                        || r.focus.is_some_and(|model| model.family().is_none())
                        || r.released_supply && r.order.is_some()
                        || r.accepted && !r.released_supply && r.order.is_none()
                })
                || national.review.is_none() && national.previous_losses != [0; FAMILIES]
            {
                return Err("Invalid production review".into());
            }
        }
        Ok(())
    }
}
