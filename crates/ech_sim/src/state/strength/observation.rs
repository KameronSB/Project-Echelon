use super::*;
use crate::state::artillery::allocation::{MAX_SOURCES_PER_SIDE, PREPARATION_PERCENT};
use crate::{
    CountryId, EnemyStrengthEstimate, FireSupportPolicy, FrontComponentKind,
    FrontageCoverageCondition, OffensiveExecutionPhase as Phase, ReserveFormationState,
};

// Each position contributes at most a four-hex disk (61 cells). Overlapping
// screens share the existing enemy footprint and cannot reveal private reserves.
const MAX_SCREENS_PER_SECTOR: usize = 8;
const MAX_SCREEN_RADIUS: u8 = 4;
const MAX_GUNS_PER_SECTOR: usize = 32;
const MAX_SUPPORT_EDGES: usize = 16;

#[derive(Default)]
struct FriendlyObservation {
    summary: FriendlyStrength,
    stock: u64,
    capacity: u64,
    reserve_commands: BTreeSet<FormationId>,
    candidates: Vec<UnitId>,
    coverage_candidates: Vec<UnitId>,
    guns: Vec<(UnitId, u64)>,
    deployed: Vec<UnitId>,
}

impl FriendlyObservation {
    fn finish(mut self, complete: bool) -> FriendlyStrength {
        self.summary.complete = complete;
        self.summary.ready_bp = complete
            .then(|| {
                ratio_bp(self.summary.ready.defence, self.summary.effective.defence)
                    .map(|value| value.min(10_000) as u16)
            })
            .flatten();
        self.summary.supply_bp = complete
            .then(|| ratio_bp(self.stock, self.capacity).map(|value| value.min(10_000) as u16))
            .flatten();
        self.summary
    }
}

struct Scope<'a> {
    formation: FormationId,
    source: FrontLineOrderId,
    generation: Option<u64>,
    primary: Option<crate::FrontComponentId>,
    edges: &'a [FrontLineEdge],
    complete: bool,
    participants: BTreeMap<UnitId, crate::OffensiveParticipantStatus>,
    coverage: StrengthCoverage,
    local: BTreeSet<MicroHexCoord>,
    roster: FriendlyObservation,
    enemy: StrengthPower,
    enemy_cells: usize,
    screens: BTreeMap<MicroHexCoord, u8>,
    recon_cells: usize,
    opportunities: Vec<StrengthOpportunity>,
}

struct FriendlyUnit {
    id: UnitId,
    specialist: Option<&'static crate::SupportDefinition>,
    nominal: StrengthPower,
    effective: StrengthPower,
    ready: bool,
    committed: bool,
    coverage_candidate: bool,
    local: bool,
    supports_current_operation: bool,
    screen_radius: u8,
    reserve: bool,
    usable_reserve: bool,
    deployed_reserve: bool,
    reserve_command: Option<FormationId>,
    stock: u32,
    capacity: u32,
}

impl FriendlyObservation {
    fn include(&mut self, unit: FriendlyUnit) {
        self.summary.nominal.include(unit.nominal);
        self.summary.effective.include(unit.effective);
        self.stock += u64::from(unit.stock);
        self.capacity += u64::from(unit.capacity);
        if let Some(formation) = unit.reserve_command {
            self.reserve_commands.insert(formation);
        }
        if unit.reserve {
            self.summary.reserve.include(unit.effective);
        }
        if unit.deployed_reserve {
            self.summary.deployed_reserve.include(unit.effective);
        }
        if !unit.ready {
            self.summary.unavailable.include(unit.effective);
            return;
        }
        self.summary.ready.include(unit.effective);
        if let Some(def) = unit.specialist {
            self.summary.ready_anti_tank += u16::from(def.anti_tank > 0);
            self.summary.ready_engineers += u16::from(def.engineering > 0);
            self.summary.ready_anti_air += u16::from(def.air_defence > 0);
        }
        if unit.local && unit.supports_current_operation && (!unit.reserve || unit.deployed_reserve)
        {
            self.summary.deployed_ready.include(unit.effective);
        }
        if unit.committed {
            self.summary.committed.include(unit.effective);
            if unit.coverage_candidate {
                self.coverage_candidates.push(unit.id);
            }
        } else if unit.usable_reserve {
            self.summary.usable_reserve.include(unit.effective);
        } else if !unit.reserve {
            self.summary.available.include(unit.effective);
            if unit.local {
                self.summary.local_available.include(unit.effective);
                self.candidates.push(unit.id);
            }
        }
    }
}

impl GameState {
    /// Current observation for command review. No retained display report is read.
    pub(in crate::state) fn assess_strength(&self, id: FormationId) -> Option<StrengthReport> {
        self.strength_observation(id).map(|(report, _, _)| report)
    }

    pub(super) fn strength_observation(
        &self,
        id: FormationId,
    ) -> Option<(StrengthReport, BTreeSet<MicroHexCoord>, StrengthWork)> {
        let formation = self.oob.formation(id)?;
        let army = match formation.kind() {
            FormationKind::Army => true,
            FormationKind::ArmyCorps => false,
            _ => return None,
        };
        let side = formation.faction();
        let country = self.command_formation_country(id);
        let source = self.front_line_by_formation.get(&id).copied();
        let topology = source.and_then(|source| self.committed_frontage_topology(source));
        let generation = topology.map(|topology| topology.generation);
        let (mut scopes, scopes_complete) = self.strength_scopes(id, side, source, army);
        let mut work = StrengthWork {
            sector_reads: scopes.len() as u64,
            ..Default::default()
        };
        let mut enemy_footprint = BTreeMap::<MicroHexCoord, (u64, usize)>::new();
        let mut targets = BTreeMap::<MicroHexCoord, usize>::new();
        let mut watches = BTreeSet::new();
        for (index, scope) in scopes.iter_mut().enumerate() {
            for edge in scope.edges {
                targets.entry(edge.opposing()).or_insert(index);
                for cell in defensive::local_cells(edge.friendly(), CONTACT_RADIUS) {
                    if self.map.get(cell).is_some() {
                        scope.local.insert(cell);
                        watches.insert(cell);
                    }
                }
                for cell in defensive::local_cells(edge.opposing(), CONTACT_RADIUS) {
                    if self.map.get(cell).is_none() {
                        continue;
                    }
                    let score = (cell.distance_to(edge.opposing()), index);
                    enemy_footprint
                        .entry(cell)
                        .and_modify(|assigned| {
                            *assigned = (*assigned).min(score);
                        })
                        .or_insert(score);
                    watches.insert(cell);
                }
            }
        }
        let mut friendly = FriendlyObservation::default();
        let roster_complete = self.observe_friendly_roster(
            id,
            side,
            country,
            army && source.is_some(),
            &mut scopes,
            &mut friendly,
            &mut work,
        );
        // Preserve every original cell's sector. Only additional hostile ground
        // can extend the sample. No new attack targets or frontage are created.
        let original_cells = enemy_footprint.len();
        if roster_complete {
            for (index, scope) in scopes.iter_mut().enumerate().filter(|(_, s)| s.complete) {
                self.observe_artillery(scope, &mut friendly);
                for (&position, &radius) in &scope.screens {
                    for cell in defensive::local_cells(position, u32::from(radius)) {
                        if !matches!(self.control_at(cell),
                            Some(TerritorialControl::Controlled(owner)) if owner != side)
                        {
                            continue;
                        }
                        if let std::collections::btree_map::Entry::Vacant(entry) =
                            enemy_footprint.entry(cell)
                        {
                            entry.insert((position.distance_to(cell), index));
                            scope.recon_cells += 1;
                            watches.insert(cell);
                        }
                    }
                }
            }
        }
        let mut enemy_total = StrengthPower::default();
        let mut defenders = BTreeMap::new();
        for (&cell, &(_, index)) in &enemy_footprint {
            work.cells_read += 1;
            scopes[index].enemy_cells += 1;
            // A candidate defender is either physically on this cell or an
            // active defender of the combat targeting this cell. Both indexes
            // are unique per Battalion. Query the union of cells exactly once.
            let estimate = self.observe_local_enemy_strength(side, cell);
            if self.has_specialists() && estimate.known_defenders > 0 {
                // An adjacent engineer may switch priority if another local
                // recipient changes, up to two steps from this position.
                watches.extend(
                    defensive::local_cells(cell, 2)
                        .into_iter()
                        .filter(|p| self.map.get(*p).is_some()),
                );
            }
            if targets.contains_key(&cell) {
                defenders.insert(cell, estimate);
            }
            let power = StrengthPower {
                attack: 0,
                defence: u64::from(estimate.defence_power),
            };
            enemy_total.include(power);
            scopes[index].enemy.include(power);
        }

        let mut opportunities = Vec::new();
        for (index, scope) in scopes.iter_mut().enumerate() {
            if !scope.complete || !roster_complete {
                continue;
            }
            let mut candidates = BTreeMap::<MicroHexCoord, Vec<UnitId>>::new();
            for &unit in &scope.roster.candidates {
                if let Some(neighbours) = self
                    .unit(unit)
                    .and_then(|unit| unit.position().checked_neighbours())
                {
                    for target in neighbours {
                        if targets.get(&target) == Some(&index) {
                            candidates.entry(target).or_default().push(unit);
                        }
                    }
                }
            }
            for (target, units) in &candidates {
                if let Some(defender) = defenders.get(target)
                    && let Some(opportunity) =
                        self.observe_strength_opportunity(*target, *defender, units, &mut work)
                {
                    scope.opportunities.push(opportunity);
                }
            }
            // A stationary holder can contribute an estimate where the existing
            // safety checks prove its removal preserves physical coverage.
            if scope.coverage.resolved && scope.opportunities.is_empty() {
                scope.opportunities = self
                    .observe_covered_opportunities(scope, index, &targets, &defenders, &mut work);
            }
            scope.opportunities.sort_by_key(opportunity_rank);
            scope.opportunities.truncate(MAX_OPPORTUNITIES);
            opportunities.extend(scope.opportunities.iter().cloned());
        }
        opportunities.sort_by_key(opportunity_rank);
        opportunities.truncate(MAX_OPPORTUNITIES);

        let mut coverage = StrengthCoverage {
            resolved: scopes_complete && !scopes.is_empty(),
            ..Default::default()
        };
        let sectors: Vec<_> = scopes
            .into_iter()
            .map(|scope| {
                coverage.include(&scope.coverage);
                SectorStrength {
                    formation: scope.formation,
                    source: scope.source,
                    generation: scope.generation,
                    anchor: scope.edges.first().map(|edge| edge.friendly()),
                    reserve_commands: scope.roster.reserve_commands.iter().copied().collect(),
                    friendly: scope.roster.finish(roster_complete),
                    enemy: enemy_observation(
                        scope.enemy,
                        scope.enemy_cells,
                        scope.recon_cells,
                        scope.complete,
                    ),
                    coverage: scope.coverage,
                    opportunities: scope.opportunities,
                }
            })
            .collect();
        let report = StrengthReport {
            formation: id,
            source,
            generation,
            observed_at: self.clock.elapsed().value(),
            sectors: if army { sectors } else { Vec::new() },
            reserve_commands: friendly.reserve_commands.iter().copied().collect(),
            friendly: friendly.finish(roster_complete),
            enemy: enemy_observation(
                enemy_total,
                enemy_footprint.len(),
                enemy_footprint.len() - original_cells,
                scopes_complete,
            ),
            coverage,
            opportunities,
        };
        Some((report, watches, work))
    }

    fn strength_scopes(
        &self,
        formation: FormationId,
        side: FactionId,
        source: Option<FrontLineOrderId>,
        army: bool,
    ) -> (Vec<Scope<'_>>, bool) {
        let Some(source) = source else {
            return (Vec::new(), false);
        };
        if !army {
            let exact = self
                .command
                .army_by_child_source
                .get(&source)
                .map(|parent| {
                    self.army_delegation(*parent)
                        .zip(self.committed_frontage_topology(*parent))
                        .filter(|(delegation, topology)| {
                            delegation.scope_generation == Some(topology.generation)
                                && self
                                    .mission_aware_delegable_primary(*parent, topology)
                                    .is_some()
                        })
                        .and_then(|(delegation, _)| delegation.scopes.get(&formation))
                        .map_or(&[][..], Vec::as_slice)
                });
            let scope = self.strength_scope(side, formation, source, exact);
            let complete = scope.complete;
            return (vec![scope], complete);
        }
        let Some(delegation) = self.army_delegation(source) else {
            return (Vec::new(), false);
        };
        let current = self
            .committed_frontage_topology(source)
            .is_some_and(|topology| {
                Some(topology.generation) == delegation.scope_generation
                    && self
                        .mission_aware_delegable_primary(source, topology)
                        .is_some()
            });
        let mut complete = current && delegation.scope_order.len() <= MAX_SECTORS;
        let mut scopes = Vec::new();
        for &corps in delegation.scope_order.iter().take(MAX_SECTORS) {
            let Some(&child) = delegation.children.get(&corps) else {
                complete = false;
                continue;
            };
            let exact_scope = current.then(|| delegation.scopes.get(&corps)).flatten();
            let current_child = self
                .oob
                .effective_parent(corps, self.clock.elapsed())
                .is_some_and(|parent| parent.id() == formation);
            let edges = exact_scope
                .filter(|_| current_child)
                .map_or(&[][..], Vec::as_slice);
            let scope = self.strength_scope(side, corps, child, Some(edges));
            complete &= scope.complete;
            scopes.push(scope);
        }
        (scopes, complete)
    }

    /// Count one possible pulse per physical gun Battalion. The local and
    /// sustained tests are alternatives. Neither is a commitment. A nearby
    /// independent detachment cannot improve the odds for this command.
    fn observe_artillery(&self, scope: &mut Scope<'_>, overall: &mut FriendlyObservation) {
        if scope.roster.guns.is_empty() {
            return;
        }
        // Use combat's finite slots, policy order and stable tie-break.
        scope.roster.guns.sort_unstable_by_key(|&(gun, _)| {
            let order = match self.artillery.records.get(&gun).map(|r| r.policy) {
                Some(FireSupportPolicy::Priority) => 0,
                Some(FireSupportPolicy::Preparation) => 1,
                _ => 2,
            };
            (self.artillery_target(gun).is_none(), order, gun)
        });
        let estimate = |members: &[UnitId], opening: bool| {
            let mut occupied = BTreeMap::new();
            let mut total = 0;
            for &(gun, mut power) in &scope.roster.guns {
                if self
                    .artillery
                    .records
                    .get(&gun)
                    .is_some_and(|r| r.policy == FireSupportPolicy::Preparation)
                {
                    if !opening {
                        continue;
                    }
                    power = (power * u64::from(PREPARATION_PERCENT)).div_ceil(100);
                }
                for edge in scope.edges.iter().take(MAX_SUPPORT_EDGES) {
                    let target = edge.opposing();
                    if occupied.get(&target).copied().unwrap_or(0) < MAX_SOURCES_PER_SIDE
                        && self
                            .artillery_target(gun)
                            .is_none_or(|id| self.active_combat_at(target) == Some(id))
                        && self.artillery_covers(gun, target)
                        && self.occupants_at(edge.friendly()).iter().any(|unit| {
                            members.contains(unit) && self.artillery_supports(gun, &[*unit])
                        })
                    {
                        *occupied.entry(target).or_default() += 1;
                        total += power;
                        break;
                    }
                }
            }
            total
        };
        let attack = estimate(&scope.roster.candidates, true);
        let sustained = estimate(&scope.roster.deployed, false);
        for summary in [&mut scope.roster.summary, &mut overall.summary] {
            summary.artillery_attack += attack;
            summary.local_available.attack += attack;
            summary.deployed_ready.attack += sustained;
        }
    }

    fn strength_scope<'a>(
        &'a self,
        side: FactionId,
        formation: FormationId,
        source: FrontLineOrderId,
        exact_edges: Option<&[FrontLineEdge]>,
    ) -> Scope<'a> {
        let topology = self.committed_frontage_topology(source);
        let primary = topology
            .filter(|topology| topology.unresolved.is_none())
            .and_then(|topology| {
                let id = topology.primary?;
                topology
                    .components
                    .iter()
                    .take(MAX_EDGES)
                    .find(|component| {
                        component.id == id && component.kind == FrontComponentKind::Open
                    })
            });
        let line = self.front_line_order(source).filter(|line| {
            line.owning_faction() == side && line.commanding_formation() == formation
        });
        let matches_scope = line.is_some()
            && primary
                .is_some_and(|component| exact_edges.is_none_or(|edges| edges == component.edges));
        let all_edges = primary
            .filter(|_| matches_scope)
            .map_or(&[][..], |c| c.edges.as_slice());
        let edges = &all_edges[..all_edges.len().min(MAX_EDGES)];
        let complete = !edges.is_empty() && all_edges.len() <= MAX_EDGES;
        let mut coverage = StrengthCoverage::default();
        if complete
            && line.is_some_and(|line| line.deployment().unit_ids().len() <= MAX_ROSTER_NODES)
            && topology.is_some_and(|topology| {
                topology.components.len() <= MAX_SECTORS
                    && topology
                        .components
                        .iter()
                        .all(|component| component.edges.len() <= MAX_EDGES)
            })
            && let Some(observed) = self.frontage_coverage_observation(source)
            && observed.resolved
            && let Some(primary) = primary
        {
            coverage.resolved = true;
            for window in observed
                .windows
                .iter()
                .filter(|window| window.component == primary.id)
            {
                coverage.windows += 1;
                coverage.gaps += usize::from(matches!(
                    window.condition,
                    FrontageCoverageCondition::Gap | FrontageCoverageCondition::CriticalGap
                ));
                coverage.critical_gaps +=
                    usize::from(window.condition == FrontageCoverageCondition::CriticalGap);
                coverage.thin += usize::from(window.condition == FrontageCoverageCondition::Thin);
                coverage.required_power += window.required_power;
                coverage.present_power += window.present_power;
                coverage.incoming_power += window.incoming_power;
            }
        }
        let participants =
            self.offensive_plan_for_source(source)
                .map_or_else(BTreeMap::new, |plan| {
                    plan.execution
                        .participants
                        .iter()
                        .take(MAX_ROSTER_NODES)
                        .map(|participant| (participant.unit_id, participant.status))
                        .collect()
                });
        Scope {
            formation,
            source,
            generation: topology.map(|topology| topology.generation),
            primary: primary.map(|component| component.id),
            edges,
            complete,
            participants,
            coverage,
            local: BTreeSet::new(),
            roster: FriendlyObservation::default(),
            enemy: StrengthPower::default(),
            enemy_cells: 0,
            screens: BTreeMap::new(),
            recon_cells: 0,
            opportunities: Vec::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn observe_friendly_roster(
        &self,
        formation: FormationId,
        side: FactionId,
        country: Option<CountryId>,
        scoped_army: bool,
        scopes: &mut [Scope<'_>],
        friendly: &mut FriendlyObservation,
        work: &mut StrengthWork,
    ) -> bool {
        let by_formation: BTreeMap<_, _> = scopes
            .iter()
            .enumerate()
            .map(|(index, scope)| (scope.formation, index))
            .collect();
        let mut pending_ids = self
            .pending_handoffs()
            .flat_map(|handoff| handoff.preview.formations.iter().copied());
        let pending: BTreeSet<_> = pending_ids.by_ref().take(MAX_ROSTER_NODES).collect();
        let mut stack = vec![(formation, None, false)];
        let mut count = 0;
        let mut complete =
            pending_ids.next().is_none() && (!self.countries.explicit || country.is_some());
        let tick = self.clock.elapsed();
        let mut seen = BTreeSet::new();
        while let Some((id, sector, transferring)) = stack.pop() {
            count += 1;
            work.roster_nodes += 1;
            let Some(record) = self.oob.formation(id).filter(|record| record.is_active()) else {
                continue;
            };
            let sector = sector.or_else(|| by_formation.get(&id).copied());
            let transferring = transferring || pending.contains(&id);
            if let Some(unit) = record.unit().and_then(|id| self.unit(id))
                && unit.faction() == side
                && unit.role() == UnitRole::Battalion
                && unit.is_on_map()
                && (!self.countries.explicit
                    || country.is_some_and(|country| self.unit_country(unit.id()) == Some(country)))
                && seen.insert(unit.id())
            {
                work.units_read += 1;
                let scope = sector.and_then(|index| scopes.get(index));
                let observation = self.observe_friendly_unit(
                    unit,
                    formation,
                    scope,
                    transferring,
                    scoped_army && scope.is_none(),
                );
                if let Some(index) = sector {
                    let sector_unit = self.observe_friendly_unit(
                        unit,
                        scopes[index].formation,
                        scope,
                        transferring,
                        false,
                    );
                    if !self.artillery.records.is_empty()
                        && sector_unit.ready
                        && sector_unit.local
                        && sector_unit.supports_current_operation
                        && (!sector_unit.reserve || sector_unit.deployed_reserve)
                    {
                        scopes[index].roster.deployed.push(unit.id());
                    }
                    if !transferring
                        && scopes[index].roster.guns.len() < MAX_GUNS_PER_SECTOR
                        && sector_unit.effective.attack > 0
                        && unit
                            .battalion_type()
                            .and_then(crate::BattalionType::artillery)
                            .is_some()
                    {
                        scopes[index]
                            .roster
                            .guns
                            .push((unit.id(), sector_unit.effective.attack));
                    }
                    if sector_unit.screen_radius != 0 {
                        let screens = &mut scopes[index].screens;
                        if screens.len() < MAX_SCREENS_PER_SECTOR
                            || screens.contains_key(&unit.position())
                        {
                            let reach = screens.entry(unit.position()).or_default();
                            *reach = (*reach).max(sector_unit.screen_radius);
                        }
                    }
                    scopes[index].roster.include(sector_unit);
                }
                friendly.include(observation);
            }
            let remaining = MAX_ROSTER_NODES.saturating_sub(count + stack.len());
            let mut children = self.oob.current_children(id, tick);
            stack.extend(
                children
                    .by_ref()
                    .take(remaining)
                    .map(|child| (child.id(), sector, transferring)),
            );
            complete &= children.next().is_none();
        }
        complete
    }

    fn observe_friendly_unit(
        &self,
        unit: &Unit,
        command: FormationId,
        scope: Option<&Scope<'_>>,
        restricted: bool,
        outside_operation: bool,
    ) -> FriendlyUnit {
        let id = unit.id();
        let source = scope.map(|scope| scope.source);
        let source_assignment = self.front_line_assignment_by_unit.get(&id).copied();
        let controller = self
            .offensive
            .controllers
            .get(&id)
            .and_then(|id| self.offensive_plan(*id));
        let own_plan = source.and_then(|source| self.offensive_plan_for_source(source));
        let admitted = scope.and_then(|scope| scope.participants.get(&id)).copied();
        let admitted_duty = admitted.is_some_and(|status| {
            use crate::OffensiveParticipantStatus::{Failed, ManualOverride, Removed, Stalled};
            matches!(status, Failed | ManualOverride | Removed | Stalled)
        });
        let excluded_attachment = own_plan.is_some_and(|plan| {
            matches!(plan.execution.phase, Phase::Active | Phase::Paused) && admitted.is_none()
        });
        let defence = source.and_then(|source| self.defensive.records.get(&source));
        let reserve_record = self
            .command
            .reserve_by_unit
            .get(&id)
            .and_then(|formation| self.command.reserves.get(formation));
        let formation_held = reserve_record.is_some_and(|record| !record.committed.contains(&id));
        let held = formation_held
            || defence.is_some_and(|record| record.reserves.contains_key(&id))
            || own_plan.is_some_and(|plan| plan.execution.reserves.selected.contains(&id));
        let deployed_reserve = reserve_record.is_some_and(|record| record.committed.contains(&id));
        let reserve = held || deployed_reserve;
        let reserve_command = reserve_record
            .filter(|record| record.owner == command)
            .map(|record| record.formation);
        let reserve_movement = self.order(id).is_some_and(|order| {
            order.status().is_active()
                && matches!(
                    order.source(),
                    MovementPlanSource::OperationalReserve { .. }
                )
        });
        let engaged = self.engagement_for_unit(id).is_some();
        // A secondary cohort can be physically close enough to the primary
        // to appear in its contact band. Its duty still belongs to the split.
        let secondary = scope.is_some_and(|scope| {
            self.front_line_unit_component(scope.source, id)
                .is_some_and(|component| Some(component) != scope.primary)
        });
        let other_assignment = restricted
            || secondary
            || admitted_duty
            || excluded_attachment
            || (outside_operation && !held)
            || self.mission_for_unit(id).is_some()
            || source_assignment.is_some_and(|assigned| {
                Some(assigned) != source || self.fallback_holds_unit(assigned, id)
            })
            || controller.is_some_and(|plan| Some(plan.source) != source)
            || defence.is_some_and(|record| {
                record.missions.contains_key(&id)
                    || record.rear_holds.contains_key(&id)
                    || record.retained_until.contains_key(&id)
            })
            || own_plan.is_some_and(|plan| {
                plan.execution.breakthroughs.is_committed(id)
                    || plan.execution.breakthroughs.is_halted(id)
                    || plan.execution.local_tasks.rejoin_cells.contains_key(&id)
                    || plan
                        .execution
                        .local_tasks
                        .active
                        .values()
                        .any(|task| task.participants.contains(&id))
            });
        let busy = engaged
            || self.has_active_destination_intent(id)
            || self
                .order(id)
                .is_some_and(|order| order.status().is_active() && !reserve_movement);
        let coverage_duty =
            defence.is_some_and(|record| record.coverage_assignments.contains_key(&id));
        let protected = own_plan.is_some_and(|plan| plan.execution.safety.holds.contains_key(&id));
        // Specialists are never adjacent attackers or coverage donors. Add indirect
        // power only after matching physical recipients on the primary.
        let artillery = unit
            .battalion_type()
            .and_then(crate::BattalionType::artillery);
        let specialist = unit
            .battalion_type()
            .and_then(crate::BattalionType::support);
        let local = artillery.is_none()
            && specialist.is_none()
            && scope.is_some_and(|scope| scope.local.contains(&unit.position()));
        let coherent = reserve_record.is_none_or(|record| {
            record.owner == command
                && matches!(
                    record.state,
                    ReserveFormationState::Coherent | ReserveFormationState::PartiallyCommitted
                )
                && !record.withdrawing.contains_key(&id)
                && !record.manual_units.contains(&id)
        });
        let mut effective = self.current_strength_power(id);
        let ready = if artillery.is_some() {
            effective.attack = u64::from(self.available_artillery_power(id));
            effective.attack > 0
        } else if specialist.is_some() {
            // Keep close defence and stocks in the roster. Conditional
            // counter-armour and engineering effects belong to actual contact.
            effective.attack = 0;
            !restricted
                && !busy
                && !reserve
                && !self.defensive_manual(id)
                && self.support_status(id).is_some_and(|s| {
                    s.assignment.is_some()
                        && s.phase == crate::ArtilleryPhase::Ready
                        && s.unavailable.is_none()
                        && s.capacity > 0
                })
        } else {
            self.offensive_ready(id, crate::OffensivePosture::Balanced)
        };
        // A stationary player-held screen observes without releasing the
        // player's hold or contributing attack to someone else's operation.
        let screen_radius = if local && ready && !other_assignment && !busy && !reserve {
            unit.battalion_definition()
                .map_or(0, |def| def.observation_radius.min(MAX_SCREEN_RADIUS))
        } else {
            0
        };
        let other_duty = other_assignment || self.defensive_manual(id);
        let supply = self.supply.config.as_ref().and_then(|config| {
            self.supply
                .stocks
                .get(&id)
                .map(|stock| (stock.stock, config.capacity(unit.role())))
        });
        let profile = unit.combat_profile();
        FriendlyUnit {
            id,
            specialist,
            nominal: StrengthPower {
                attack: u64::from(artillery.map_or(profile.attack(), |def| def.firepower)),
                defence: u64::from(profile.defence()),
            },
            effective,
            ready,
            committed: other_duty || busy || coverage_duty || protected,
            coverage_candidate: coverage_duty
                && !other_duty
                && !busy
                && !protected
                && !reserve
                && local,
            local,
            supports_current_operation: !other_duty,
            screen_radius,
            reserve,
            usable_reserve: held && coherent && !reserve_movement,
            deployed_reserve,
            reserve_command,
            stock: supply.map_or(0, |(stock, _)| stock),
            capacity: supply.map_or(0, |(_, capacity)| capacity),
        }
    }

    fn current_strength_power(&self, id: UnitId) -> StrengthPower {
        StrengthPower {
            attack: u64::from(self.aggregate_unit_combat_value(&[id], true)),
            defence: u64::from(self.aggregate_unit_combat_value(&[id], false)),
        }
    }

    fn observe_strength_opportunity(
        &self,
        target: MicroHexCoord,
        defender: EnemyStrengthEstimate,
        candidates: &[UnitId],
        work: &mut StrengthWork,
    ) -> Option<StrengthOpportunity> {
        if self.active_combat_at(target).is_some() {
            return None;
        }
        if candidates.is_empty() {
            return None;
        }
        if defender.known_defenders == 0 {
            return None;
        }
        work.opportunity_checks += 1;
        let friendly_attack = u64::from(
            self.observe_local_friendly_attack(candidates, target)
                .attack_power,
        );
        if friendly_attack == 0 {
            return None;
        }
        let enemy = StrengthPower {
            attack: 0,
            defence: u64::from(defender.defence_power),
        };
        Some(StrengthOpportunity {
            target,
            friendly_attack,
            enemy_defence: StrengthRange {
                minimum: enemy,
                maximum: Some(enemy),
            },
            ratio_bp: ratio_bp(friendly_attack, enemy.defence),
        })
    }

    fn observe_covered_opportunities(
        &self,
        scope: &Scope<'_>,
        index: usize,
        targets: &BTreeMap<MicroHexCoord, usize>,
        defenders: &BTreeMap<MicroHexCoord, EnemyStrengthEstimate>,
        work: &mut StrengthWork,
    ) -> Vec<StrengthOpportunity> {
        const DONOR_CHECKS: usize = 4;
        let mut opportunities = Vec::new();
        for &id in scope.roster.coverage_candidates.iter().take(DONOR_CHECKS) {
            let Some(neighbours) = self
                .unit(id)
                .and_then(|unit| unit.position().checked_neighbours())
            else {
                continue;
            };
            let one_donor = neighbours
                .iter()
                .filter(|target| targets.get(target) == Some(&index))
                .filter_map(|&target| {
                    self.observe_strength_opportunity(target, *defenders.get(&target)?, &[id], work)
                })
                .min_by_key(opportunity_rank);
            if let Some(entry) = one_donor {
                work.donor_checks += 1;
                if self.coverage_donors_are_safe(scope.source, &BTreeSet::from([id])) {
                    opportunities.push(entry);
                }
            }
        }
        opportunities.sort_by_key(opportunity_rank);
        let mut seen = BTreeSet::new();
        opportunities.retain(|entry| seen.insert(entry.target));
        opportunities
    }
}

impl StrengthCoverage {
    fn include(&mut self, coverage: &Self) {
        self.resolved &= coverage.resolved;
        self.windows += coverage.windows;
        self.gaps += coverage.gaps;
        self.critical_gaps += coverage.critical_gaps;
        self.thin += coverage.thin;
        self.required_power += coverage.required_power;
        self.present_power += coverage.present_power;
        self.incoming_power += coverage.incoming_power;
    }
}

fn enemy_observation(
    power: StrengthPower,
    cells: usize,
    recon_cells: usize,
    complete: bool,
) -> EnemyStrength {
    if cells == 0 {
        return EnemyStrength::default();
    }
    EnemyStrength {
        deployed: Some(StrengthRange {
            minimum: power,
            maximum: complete.then_some(power),
        }),
        reserve: None,
        provenance: StrengthProvenance::LocalContact,
        sampled_cells: cells,
        recon_cells,
        complete,
        attack_observed: false,
    }
}

fn opportunity_rank(opportunity: &StrengthOpportunity) -> (Reverse<Option<u64>>, MicroHexCoord) {
    (Reverse(opportunity.ratio_bp), opportunity.target)
}
