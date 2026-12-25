//! Fixed-tick supply processing. Derived fields never perform work during reads.
use super::*;
use crate::CountryId;
use crate::supply::{
    SUPPLY_RATION_SCALE, SupplyAccessReason, SupplyConfig, SupplyField, SupplySource,
    SupplySourceId, SupplySourceStatus, SupplyState, SupplyWorkDiagnostics, UnitSupplyStatus,
    apply_supply_modifier,
};
use std::collections::BinaryHeap;

type RefillClaims = BTreeMap<SupplySourceId, Vec<(UnitId, u32, u32)>>;

impl GameState {
    /// Scenario-authored fresh-session installation; no runtime policy mutation.
    /// Existing physical units receive the authored initial stock endowment.
    /// Subsequently created physical HQs start empty and consume only themselves.
    pub fn enable_supply(&mut self, config: SupplyConfig) -> Result<(), String> {
        if self.countries.explicit {
            return Err("install supply sources before binding scenario country ownership".into());
        }
        if self.clock.elapsed() != SimTick::ZERO
            || self.supply.config.is_some()
            || !self.orders.is_empty()
            || !self.combats.is_empty()
            || !self.front_line_orders.is_empty()
        {
            return Err("supply policy must be installed before opening orders or ticks".into());
        }
        config.validate_map(&self.map)?;
        if self.units.len() > crate::supply::MAX_SUPPLY_UNITS {
            return Err("supply unit budget exceeded".into());
        }
        self.supply = SupplyState {
            next_cycle_tick: config.cycle_ticks,
            config: Some(config),
            ..SupplyState::default()
        };
        for unit in self.units.values() {
            self.supply.insert_unit(unit, true);
        }
        Ok(())
    }

    #[must_use]
    pub fn supply_config(&self) -> Option<&SupplyConfig> {
        self.supply.config.as_ref()
    }
    #[must_use]
    pub const fn supply_state(&self) -> &SupplyState {
        &self.supply
    }
    #[must_use]
    pub fn supply_revision(&self) -> u64 {
        self.supply
            .cycle
            .saturating_add(self.control_revision)
            .saturating_add(self.occupancy_revision)
            .saturating_add(self.combat_revision)
    }
    pub(crate) fn validate_supply_snapshot(&self, supply: &SupplyState) -> Result<(), String> {
        supply.validate_saved(&self.units, self.clock.elapsed())?;
        if self.countries.explicit
            && supply.rationing_remainders.keys().any(|&(source, unit)| {
                self.source_country(source)
                    .is_none_or(|owner| self.unit_country(unit) != Some(owner))
            })
        {
            return Err(
                "saved supply rationing links another country's source and recipient".into(),
            );
        }
        Ok(())
    }
    /// Restore retained values, never consume/refill or re-endow on load.
    pub(crate) fn restore_supply(&mut self, mut supply: SupplyState) -> Result<(), String> {
        self.validate_supply_snapshot(&supply)?;
        if let Some(config) = &supply.config {
            config.validate_map(&self.map)?;
        }
        supply.cache = Default::default();
        self.supply = supply;
        Ok(())
    }

    #[must_use]
    pub fn supply_work_diagnostics(&self) -> SupplyWorkDiagnostics {
        let mut work = self.supply.cache.work;
        work.pending_sources = self.supply.config.as_ref().map_or(0, |config| {
            if self.supply.cache.observed == Some(self.supply_input_revisions()) {
                0
            } else {
                config.sources.len()
            }
        });
        work.budget_limited_sources = self
            .supply
            .cache
            .fields
            .values()
            .filter(|field| field.budget_exceeded)
            .count();
        work.estimated_resident_bytes = self.supply.stocks.len() * 72
            + self.supply.rationing_remainders.len() * 64
            + self.supply.cache.blocked.len() * 64
            + self
                .supply
                .cache
                .fields
                .values()
                .map(|field| field.costs.len() * 64 + 96)
                .sum::<usize>();
        if let Some(config) = &self.supply.config {
            work.estimated_resident_bytes += std::mem::size_of::<SupplyState>()
                + std::mem::size_of::<SupplyConfig>()
                + config.sources.capacity() * std::mem::size_of::<SupplySource>();
        }
        work
    }
    pub fn reset_supply_work_diagnostics(&mut self) {
        self.supply.cache.work = Default::default();
    }

    #[must_use]
    pub fn unit_supply_status(&self, id: UnitId) -> Option<UnitSupplyStatus> {
        let config = self.supply.config.as_ref()?;
        let unit = self.units.get(&id)?;
        let stock = self.supply.stocks.get(&id)?;
        let (source, reason) = if !unit.is_on_map() {
            (None, SupplyAccessReason::OffMap)
        } else if self.supply.cache.observed != Some(self.supply_input_revisions()) {
            (None, SupplyAccessReason::Pending)
        } else {
            self.supply_connection(unit)
        };
        let (attack_basis_points, recovery_basis_points) = self.supply.modifiers(unit);
        Some(UnitSupplyStatus {
            last_demand: stock.last_demand,
            stock: stock.stock,
            capacity: config.capacity(unit.role()),
            demand_per_cycle: self.supply_demand(unit),
            last_consumed: stock.last_consumed,
            last_refill: stock.last_refill,
            source,
            reason,
            national_reserve_exhausted: self.countries.national_supply
                && source
                    .and_then(|id| self.source_country(id))
                    .and_then(|owner| self.country(owner))
                    .is_some_and(|country| country.national_supply == 0),
            attack_basis_points,
            recovery_basis_points,
        })
    }

    pub fn supply_sources_status(&self) -> impl Iterator<Item = SupplySourceStatus> + '_ {
        self.supply
            .config
            .iter()
            .flat_map(|config| &config.sources)
            .map(|source| {
                let pending = self.supply.cache.observed != Some(self.supply_input_revisions());
                let field = self.supply.cache.fields.get(&source.id);
                let active =
                    !pending && field.is_some_and(|field| field.active && !field.budget_exceeded);
                let reason = if pending {
                    SupplyAccessReason::Pending
                } else if field.is_some_and(|field| field.budget_exceeded) {
                    SupplyAccessReason::FieldBudgetExceeded
                } else if active {
                    SupplyAccessReason::Connected
                } else {
                    SupplyAccessReason::SourceDisabled
                };
                SupplySourceStatus {
                    id: source.id,
                    faction: source.faction,
                    location: source.location,
                    output_per_cycle: source.output_per_cycle,
                    range_cost: source.range_cost,
                    active,
                    reason,
                }
            })
    }

    #[must_use]
    pub fn formation_supply_summary(
        &self,
        formation: FormationId,
    ) -> Option<crate::FormationSupplySummary> {
        self.supply.config.as_ref()?;
        self.oob.formation(formation)?;
        let mut ids = self
            .oob
            .effective_descendant_unit_ids(formation, self.clock.elapsed())
            .into_iter()
            .collect::<BTreeSet<_>>();
        // HQs are physical consumers once, never a subordinate-stock proxy.
        let mut pending = vec![formation];
        let mut visited = BTreeSet::new();
        while let Some(current) = pending.pop() {
            if !visited.insert(current) {
                continue;
            }
            let Some(record) = self.oob.formation(current) else {
                continue;
            };
            if !record.is_active() {
                continue;
            }
            if let Some(hq) = record.hq_unit() {
                ids.insert(hq);
            }
            pending.extend(
                self.oob
                    .effective_children(current, self.clock.elapsed())
                    .into_iter()
                    .map(FormationRecord::id),
            );
        }
        let mut summary = crate::FormationSupplySummary::default();
        let mut weighted_fraction = 0_u64;
        for id in ids {
            if !self.units.get(&id).is_some_and(Unit::is_on_map) {
                continue;
            }
            let Some(status) = self.unit_supply_status(id) else {
                continue;
            };
            let weight = u64::from(status.demand_per_cycle);
            summary.units += 1;
            summary.demand_per_cycle += weight;
            summary.last_refill += u64::from(status.last_refill);
            weighted_fraction +=
                u64::from(status.stock) * 10_000 / u64::from(status.capacity.max(1)) * weight;
        }
        summary.stock_basis_points =
            (weighted_fraction / summary.demand_per_cycle.max(1)).min(10_000) as u16;
        Some(summary)
    }

    fn supply_input_revisions(&self) -> (u64, u64, u64) {
        (
            self.control_revision,
            self.occupancy_revision,
            self.combat_revision,
        )
    }
    fn supply_demand(&self, unit: &Unit) -> u32 {
        let Some(config) = &self.supply.config else {
            return 0;
        };
        if !unit.is_on_map() {
            return 0;
        }
        let engaged = self.engagements.contains_key(&unit.id());
        let moving = self.active_movement_order_ids.contains(&unit.id());
        config.demand_for(unit, engaged, moving)
    }

    fn supply_connection(&self, unit: &Unit) -> (Option<SupplySourceId>, SupplyAccessReason) {
        let Some(config) = &self.supply.config else {
            return (None, SupplyAccessReason::Pending);
        };
        let mut best = None;
        let mut any_active = false;
        let mut any_limited = false;
        let owner = self
            .countries
            .explicit
            .then(|| self.unit_country(unit.id()))
            .flatten();
        for source in config.sources.iter().filter(|source| {
            source.faction == unit.faction()
                && (!self.countries.explicit
                    || owner.is_some_and(|id| self.source_country(source.id) == Some(id)))
        }) {
            let Some(field) = self.supply.cache.fields.get(&source.id) else {
                continue;
            };
            any_active |= field.active;
            any_limited |= field.budget_exceeded;
            if let Some(&cost) = field.costs.get(&unit.position()) {
                let choice = (cost, source.id);
                if best.is_none_or(|old| choice < old) {
                    best = Some(choice);
                }
            }
        }
        if let Some((_, source)) = best {
            (Some(source), SupplyAccessReason::Connected)
        } else if any_limited {
            (None, SupplyAccessReason::FieldBudgetExceeded)
        } else if any_active {
            (None, SupplyAccessReason::NoConnection)
        } else {
            (None, SupplyAccessReason::SourceDisabled)
        }
    }

    /// Called immediately before the occupancy revision advances. A friendly
    /// move cannot remove a hostile obstruction unless the origin was already
    /// blocked for the other side. A gap (spawn, removal, unsafe entry) keeps
    /// the proof cold until the next complete check. Readers still see Pending.
    pub(super) fn note_supply_entry(
        &mut self,
        origin: MicroHexCoord,
        faction: FactionId,
        destination: TerritorialControl,
    ) {
        let cache = &mut self.supply.cache;
        if cache.observed.is_some()
            && cache.clear_through == self.occupancy_revision
            && destination != TerritorialControl::Controlled(faction.opposite())
            && !cache.blocked.contains(&(faction.opposite(), origin))
        {
            cache.clear_through = self.occupancy_revision.saturating_add(1);
        }
    }

    fn refresh_supply_fields(&mut self) {
        let revisions = self.supply_input_revisions();
        if self.supply.cache.observed == Some(revisions) {
            return;
        }
        self.supply.cache.work.cache_input_checks += 1;
        let cache = &mut self.supply.cache;
        if cache.clear_through == self.occupancy_revision
            && self.occupancy_revision != u64::MAX
            && self.control_revision != u64::MAX
            && self.combat_revision != u64::MAX
            && cache.observed.is_some_and(|(control, _, combat)| {
                control == self.control_revision && combat == self.combat_revision
            })
        {
            cache.observed = Some(revisions);
            return;
        }
        cache.clear_through = self.occupancy_revision;
        cache.work.obstruction_cells_checked = cache
            .work
            .obstruction_cells_checked
            .saturating_add(self.occupancy.len() as u64);
        let mut blocked = BTreeSet::new();
        for (&coordinate, ids) in &self.occupancy {
            for id in ids {
                if let Some(unit) = self.units.get(id) {
                    let deprived = unit.faction().opposite();
                    if self.control_at(coordinate) == Some(TerritorialControl::Controlled(deprived))
                    {
                        blocked.insert((deprived, coordinate));
                    }
                }
            }
        }
        // A combat target is contested for both factions even when its existing
        // territorial flag remains friendly to its defending faction.
        for &coordinate in self.active_combat_by_target.keys() {
            if let Some(TerritorialControl::Controlled(owner)) = self.control_at(coordinate) {
                blocked.insert((owner, coordinate));
            }
        }
        if self.supply.cache.control_revision != Some(self.control_revision)
            || self.supply.cache.blocked != blocked
        {
            self.supply.cache.blocked = blocked;
            self.supply.cache.control_revision = Some(self.control_revision);
            let config = self.supply.config.as_ref().cloned();
            if let Some(config) = config {
                let mut fields = BTreeMap::new();
                for source in &config.sources {
                    let (field, nodes) = self.build_supply_field(&config, source);
                    self.supply.cache.work.visited_nodes += nodes;
                    self.supply.cache.work.field_rebuilds += 1;
                    fields.insert(source.id, field);
                }
                // Atomic complete-field publication; over-budget fields are
                // empty as a whole, never partial stale-path access.
                self.supply.cache.fields = fields;
            }
        }
        self.supply.cache.observed = Some(revisions);
    }

    fn build_supply_field(
        &self,
        config: &SupplyConfig,
        source: &SupplySource,
    ) -> (SupplyField, u64) {
        let legal = |coordinate| {
            self.map
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
                && self.control_at(coordinate)
                    == Some(TerritorialControl::Controlled(source.faction))
                && !self
                    .supply
                    .cache
                    .blocked
                    .contains(&(source.faction, coordinate))
        };
        if !legal(source.location) {
            return (SupplyField::default(), 0);
        }
        let mut costs = BTreeMap::from([(source.location, 0_u32)]);
        let mut frontier = BinaryHeap::from([Reverse((0_u32, source.location))]);
        let mut visited = 0_u64;
        while let Some(Reverse((cost, coordinate))) = frontier.pop() {
            if costs.get(&coordinate).copied() != Some(cost) {
                continue;
            }
            if visited >= u64::from(config.field_node_budget) {
                return (
                    SupplyField {
                        active: true,
                        budget_exceeded: true,
                        ..SupplyField::default()
                    },
                    visited,
                );
            }
            visited += 1;
            for next in coordinate.checked_neighbours().into_iter().flatten() {
                if !legal(next) {
                    continue;
                }
                let Some(tile) = self.map.get(next) else {
                    continue;
                };
                let terrain = match tile.terrain() {
                    ech_core::TerrainClass::Plains => 0,
                    ech_core::TerrainClass::Hills => 1,
                    ech_core::TerrainClass::Mountains => 2,
                };
                let river = match self.river_crossings.presence(coordinate, next) {
                    ech_core::imported_rivers::RiverPresence::Present { class } => config
                        .river_cost
                        .get(usize::from(class.saturating_sub(1)))
                        .copied()
                        .unwrap_or(0),
                    // Unknown sides stay unknown and get no inferred effects.
                    _ => 0,
                };
                let next_cost = cost
                    .saturating_add(config.terrain_cost[terrain])
                    .saturating_add(river);
                if next_cost > source.range_cost
                    || costs.get(&next).is_some_and(|&known| known <= next_cost)
                {
                    continue;
                }
                costs.insert(next, next_cost);
                frontier.push(Reverse((next_cost, next)));
            }
        }
        (
            SupplyField {
                costs,
                active: true,
                budget_exceeded: false,
            },
            visited,
        )
    }

    /// Stock changes remain visible to the client. Command summaries reduce
    /// position, organisation and physical power, none of which is changed
    /// by a supply cycle. The supply phase already notifies strength and
    /// planners of modifier changes. Keep each reserve notification and
    /// every independent change, including equipment deliveries.
    pub(super) fn publish_supply_changes(
        &mut self,
        changed: &mut Vec<UnitId>,
        progress_only: &mut Vec<UnitId>,
    ) {
        let mut supply = self.process_supply();
        if !self.command.reserve_by_unit.is_empty() {
            supply.retain(|id| {
                if self.command.reserve_by_unit.contains_key(id) {
                    changed.push(*id);
                    false
                } else {
                    true
                }
            });
        }
        if progress_only.is_empty() && !supply.is_empty() {
            *progress_only = supply;
        } else {
            progress_only.extend(supply);
        }
    }

    /// End-tick order: ordinary movement/capture/combat complete; refresh fields;
    /// on cadence consume demand, ration/refill once; then Organisation recovery.
    /// Combat and planning consume the previous completed tick's stock modifier.
    pub(super) fn process_supply(&mut self) -> Vec<UnitId> {
        if self.supply.config.is_none() {
            return Vec::new();
        }
        let started = std::time::Instant::now();
        self.refresh_supply_fields();
        let mut changed = Vec::new();
        if self.clock.elapsed().value() >= self.supply.next_cycle_tick {
            let Some(config) = self.supply.config.clone() else {
                return changed;
            };
            let mut claims = RefillClaims::new();
            let mut old_modifiers = Vec::new();
            changed.reserve(self.units.len());
            for (&id, unit) in &self.units {
                let demand = self.supply_demand(unit);
                let (source, _) = self.supply_connection(unit);
                self.supply.cache.work.cycle_unit_visits += 1;
                let Some(stock) = self.supply.stocks.get_mut(&id) else {
                    continue;
                };
                stock.last_demand = demand;
                let opening = stock.stock;
                stock.last_consumed = stock.stock.min(demand);
                stock.stock -= stock.last_consumed;
                stock.last_refill = 0;
                self.supply.cache.work.consumed += u64::from(stock.last_consumed);
                if unit.is_on_map() {
                    // Delivery can only increase the post-consumption stock.
                    // Ammunition diverts at most one newly credited point.
                    // Full effectiveness here therefore stays full throughout.
                    if config.stock_modifier(unit.role(), stock.stock) != 10_000 {
                        old_modifiers.push((id, config.stock_modifier(unit.role(), opening)));
                    }
                    let request = config
                        .capacity(unit.role())
                        .saturating_sub(stock.stock)
                        .min(config.refill_limit(unit.role()));
                    if let Some(source) = source.filter(|_| request > 0) {
                        claims
                            .entry(source)
                            .or_default()
                            .push((id, request, demand));
                    }
                    changed.push(id);
                }
            }
            let national_budgets = self
                .countries
                .national_supply
                .then(|| self.national_source_budgets(&config, &claims));
            for source in &config.sources {
                let Some(claimants) = claims.remove(&source.id) else {
                    continue;
                };
                let (output, funding) = if let Some(budgets) = &national_budgets {
                    let Some(&(owner, budget)) = budgets.get(&source.id) else {
                        continue;
                    };
                    let Some(country) = self.countries.entries.get_mut(&owner) else {
                        continue;
                    };
                    if budget == 0 {
                        continue;
                    }
                    (budget, Some((owner, country)))
                } else {
                    (source.output_per_cycle, None)
                };
                let mut delivered = 0;
                for (id, credit) in ration_supply(
                    source.id,
                    output,
                    claimants,
                    &mut self.supply.rationing_remainders,
                ) {
                    if let Some(stock) = self.supply.stocks.get_mut(&id) {
                        stock.stock += credit;
                        stock.last_refill = credit;
                        delivered += u64::from(credit);
                        // Convert a point of this delivery, never a second
                        // claim against the source. Keep a stationary ration
                        // available before assigning anything to ammunition.
                        if credit > 0
                            && let Some(record) = self.artillery.records.get_mut(&id)
                            && let Some(unit) = self.units.get(&id)
                            && let Some(class) = unit
                                .battalion_type()
                                .and_then(crate::BattalionType::artillery)
                            && stock.stock > config.demand_for(unit, false, false)
                            && record.accept_ammunition_point(class.ammunition_capacity)
                        {
                            stock.stock -= 1;
                            self.supply.cache.work.consumed += 1;
                        }
                    }
                }
                if let Some((owner, country)) = funding {
                    // Budgets across all of this country's sources were capped
                    // together. Only stock actually credited is charged.
                    country.national_supply -= delivered;
                    country.delivered_supply += delivered;
                    if let Some(industry) = self.production.get_mut(&owner) {
                        industry.record_delivery(self.clock.elapsed().value(), delivered);
                    }
                }
                self.supply.cache.work.delivered += delivered;
            }
            self.supply.cycle += 1;
            self.supply.next_cycle_tick = self
                .supply
                .next_cycle_tick
                .saturating_add(config.cycle_ticks);
            self.supply.cache.work.cycles += 1;
            self.unit_state_revision = self.unit_state_revision.saturating_add(1);
            let coordinates = old_modifiers
                .into_iter()
                .filter_map(|(id, previous)| {
                    let unit = self.units.get(&id)?;
                    (previous != self.supply.modifiers(unit).0).then_some(unit.position())
                })
                .collect::<Vec<_>>();
            // Local consumed attack-power inputs include nonparticipant peers.
            // This wake keeps retained planner equality in charge of decisions;
            // failed-contact latches and manual leases remain untouched.
            self.wake_offensives_at(&coordinates);
            self.wake_defensive_at(&coordinates);
        }
        self.supply.cache.work.elapsed_nanoseconds = self
            .supply
            .cache
            .work
            .elapsed_nanoseconds
            .saturating_add(started.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64);
        changed
    }

    /// Divide each opening stockpile between sources with connected claimants.
    /// A source can use at most its throughput and its actual requested refill.
    /// Sharing weights are the combined unit demand behind each source.
    fn national_source_budgets(
        &self,
        config: &SupplyConfig,
        claims: &RefillClaims,
    ) -> BTreeMap<SupplySourceId, (CountryId, u32)> {
        let mut by_country = BTreeMap::<CountryId, Vec<_>>::new();
        for source in &config.sources {
            let (Some(owner), Some(claimants)) =
                (self.source_country(source.id), claims.get(&source.id))
            else {
                continue;
            };
            let requested = claimants
                .iter()
                .map(|&(_, request, _)| u64::from(request))
                .sum::<u64>();
            let capacity = requested.min(u64::from(source.output_per_cycle)) as u32;
            let demand = claimants
                .iter()
                .map(|&(_, _, weight)| u64::from(weight))
                .sum::<u64>();
            by_country
                .entry(owner)
                .or_default()
                .push((source.id, capacity, demand));
        }
        let mut budgets = BTreeMap::new();
        for (owner, sources) in by_country {
            let Some(country) = self.country(owner) else {
                continue;
            };
            // Validated policy permits at most eight sources at 1M points each.
            let requested = sources.iter().map(|&(_, cap, _)| cap).sum::<u32>();
            if country.national_supply >= u64::from(requested) {
                budgets.extend(sources.into_iter().map(|(id, cap, _)| (id, (owner, cap))));
            } else if country.national_supply > 0 {
                // This cycle exhausts the stockpile. V1 has no inflows, so there
                // cannot be a later national shortage to owe fractional shares to.
                let credits = ration_weighted(
                    owner,
                    country.national_supply as u32,
                    sources,
                    &mut BTreeMap::new(),
                );
                budgets.extend(
                    credits
                        .into_iter()
                        .map(|(id, credit)| (id, (owner, credit))),
                );
            }
        }
        budgets
    }

    /// Shared attack aggregation for combat, estimates and retained planner inputs.
    pub(super) fn aggregate_unit_combat_value(&self, participants: &[UnitId], attack: bool) -> u32 {
        if self.supply.config.is_none() || !attack {
            return aggregate_combat_value(&self.units, participants, attack);
        }
        participants
            .iter()
            .filter_map(|id| self.units.get(id))
            .map(|unit| {
                let value = aggregate_combat_value(&self.units, &[unit.id()], attack);
                if attack {
                    apply_supply_modifier(value, self.supply.modifiers(unit).0)
                } else {
                    value
                }
            })
            .sum()
    }
}

/// Capped demand-weighted proportional rationing. Saturated requests are removed
/// in ascending request/weight order; remaining fractional shares carry signed
/// millionth-point debt. Highest debt receives residual points, then stable ID.
/// Thus equal repeated shortages rotate through recipients without ID starvation.
fn ration_supply(
    source: SupplySourceId,
    output: u32,
    claims: Vec<(UnitId, u32, u32)>,
    remainders: &mut BTreeMap<(SupplySourceId, UnitId), i64>,
) -> Vec<(UnitId, u32)> {
    ration_weighted(source, output, claims, remainders)
}

fn ration_weighted<Pool: Copy + Ord, Recipient: Copy + Ord, Weight: Into<u64> + Copy>(
    source: Pool,
    output: u32,
    mut claims: Vec<(Recipient, u32, Weight)>,
    remainders: &mut BTreeMap<(Pool, Recipient), i64>,
) -> Vec<(Recipient, u32)> {
    // Validated inputs bound the largest budget × weight product by
    // (8 sources × 1M throughput) × (65,536 units × 1M demand), below 2^60.
    // The fractional numerator uses the smaller 1M quantisation scale.
    claims.sort_by(|a, b| {
        (u64::from(a.1) * b.2.into())
            .cmp(&(u64::from(b.1) * a.2.into()))
            .then_with(|| a.0.cmp(&b.0))
    });
    let mut budget = u64::from(output).min(claims.iter().map(|claim| u64::from(claim.1)).sum());
    let mut weight: u64 = claims.iter().map(|claim| claim.2.into()).sum();
    let mut credits = Vec::new();
    let mut start = 0;
    while let Some(&(id, request, demand)) = claims.get(start) {
        if budget * demand.into() < u64::from(request) * weight {
            break;
        }
        credits.push((id, request));
        budget -= u64::from(request);
        weight -= demand.into();
        start += 1;
    }
    let mut residual = Vec::new();
    let mut assigned = 0_u64;
    for &(id, request, demand) in &claims[start..] {
        let numerator = budget * demand.into();
        let credit = numerator / weight.max(1);
        let debt = remainders.entry((source, id)).or_default();
        *debt += ((numerator % weight.max(1)) * SUPPLY_RATION_SCALE as u64 / weight.max(1)) as i64;
        residual.push((id, request, credit as u32, *debt));
        assigned += credit;
    }
    residual.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.0.cmp(&b.0)));
    let mut left = budget.saturating_sub(assigned);
    for (id, request, credit, _) in &mut residual {
        if left > 0 && *credit < *request {
            *credit += 1;
            left -= 1;
            if let Some(debt) = remainders.get_mut(&(source, *id)) {
                *debt -= SUPPLY_RATION_SCALE;
            }
        }
    }
    credits.extend(residual.into_iter().map(|(id, _, credit, _)| (id, credit)));
    credits
}

#[cfg(test)]
mod tests;
