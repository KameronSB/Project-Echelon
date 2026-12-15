//! Test-only observations. Tick samples exclude player admission and these checks.
use super::*;

pub(super) struct Evidence {
    roster: BTreeMap<UnitId, (CountryId, UnitRole, MicroHexCoord)>,
    control: BTreeMap<MicroHexCoord, TerritorialControl>,
    revision: u64,
    consumed: BTreeMap<CountryId, u64>,
    steps: usize,
    captured: usize,
    combat_ticks: usize,
    first_contact: Option<u64>,
    max_occupied: usize,
    max_reserves: usize,
    max_participants: usize,
    max_submissions: u64,
    peak_backlog: usize,
    last_phase: String,
    samples: Vec<u128>,
}

impl Evidence {
    pub(super) fn new(state: &GameState) -> Self {
        let roster = state
            .units()
            .map(|u| {
                (
                    u.id(),
                    (state.unit_country(u.id()).unwrap(), u.role(), u.position()),
                )
            })
            .collect();
        Self {
            roster,
            control: state.control().collect(),
            revision: state.control_revision(),
            consumed: BTreeMap::new(),
            steps: 0,
            captured: 0,
            combat_ticks: 0,
            first_contact: None,
            max_occupied: 0,
            max_reserves: 0,
            max_participants: 0,
            max_submissions: 0,
            peak_backlog: 0,
            last_phase: String::new(),
            samples: Vec::new(),
        }
    }

    pub(super) fn tick(&mut self, state: &mut GameState) -> TickOutcome {
        let prior = state.opponent().unwrap().submissions;
        let start = Instant::now();
        let outcome = state.advance_one_tick_detailed();
        self.samples.push(start.elapsed().as_nanos());
        let tick = state.clock().elapsed().value();
        let ai = state.opponent().unwrap();
        let submitted = ai.submissions - prior;
        assert!(submitted <= 1 && ai.submissions <= ai.reviews);
        assert!(ai.history.len() <= 24 && ai.next_review > tick);
        self.max_submissions = self.max_submissions.max(submitted);
        self.peak_backlog = self
            .peak_backlog
            .max(state.intelligence_diagnostics().backlog);
        state.validate_combat_indexes().unwrap();
        state.validate_movement_order_index().unwrap();
        state.validate_destination_intent_index().unwrap();
        self.account(state, tick);
        if state.combats().any(|c| c.status() == CombatStatus::Active) {
            self.combat_ticks += 1;
            self.first_contact.get_or_insert(tick);
        }
        let phase = format!("{:?}", ai.phase);
        if phase != self.last_phase || submitted > 0 {
            println!(
                "AI {:?} tick={tick} {phase} next={} submissions={} latest={:?}",
                ai.faction,
                ai.next_review,
                ai.submissions,
                ai.history.last()
            );
            self.last_phase = phase;
        }
        if let Some(source) = ai.source {
            let delegation = state.army_delegation(source).expect("AI Army delegation");
            assert_eq!(ai.army, Some(delegation.army));
            assert_eq!(
                state.command_formation_country(delegation.army),
                Some(ai.country)
            );
            assert_eq!(delegation.children.len(), ai.corps.len());
            assert!(ai.corps.len() >= 2);
            let reserve = state
                .reserve_formation(ai.reserve.unwrap())
                .expect("held formation");
            assert!(ai.corps.contains(&reserve.owner));
            assert!(!reserve.participants.is_empty());
            assert!(
                reserve
                    .participants
                    .iter()
                    .all(|&id| state.unit_country(id) == Some(ai.country))
            );
            let mut holders = 0;
            let mut reserves = 0;
            for (&corps, &line) in &delegation.children {
                assert_eq!(state.command_formation_country(corps), Some(ai.country));
                let defence = state.defensive_operation(line).expect("Corps defence");
                assert_eq!(defence.owner, corps);
                if let Some(front) = state.physical_frontage_observation(line) {
                    holders += front.occupied();
                    reserves += front.reserve_available;
                }
            }
            self.max_occupied = self.max_occupied.max(holders);
            self.max_reserves = self.max_reserves.max(reserves);
        }
        if let Some(report) = ai.plan.and_then(|id| state.operational_progress(id)) {
            if report.active_lanes > 0 {
                self.max_participants = self.max_participants.max(report.participants);
            }
            if submitted > 0 || matches!(tick, 96 | 384 | 1440 | 2880) {
                println!(
                    "AI tick={tick} objective={:?} {} active_lanes={} admitted={} moving={} engaged={} reserve={} failed={} held={}/{}",
                    ai.objective,
                    report.reason.label(),
                    report.active_lanes,
                    report.participants,
                    report.moving,
                    report.engaged,
                    report.reserves,
                    report.failed_contacts,
                    report.held,
                    report.objectives
                );
            }
        }
        outcome
    }

    /// Check every physical identity, every entry causing a control revision
    /// and both national and local supply balances, including new empty HQs.
    fn account(&mut self, state: &GameState, tick: u64) {
        let ai = state.opponent().unwrap();
        let mut stocks = BTreeMap::<CountryId, u64>::new();
        for unit in state.units() {
            let id = unit.id();
            let owner = state.unit_country(id).unwrap();
            assert_eq!(state.country(owner).unwrap().faction, unit.faction());
            let previous = self.roster.entry(id).or_insert_with(|| {
                assert_eq!(unit.role(), UnitRole::Headquarters);
                (owner, unit.role(), unit.position())
            });
            assert_eq!((previous.0, previous.1), (owner, unit.role()));
            if previous.2 != unit.position() && unit.role() == UnitRole::Battalion {
                self.steps += usize::from(owner == ai.country);
                let cell = unit.position();
                let control = state.control_at(cell).unwrap();
                if self.control.insert(cell, control) != Some(control) {
                    assert_eq!(control, TerritorialControl::Controlled(unit.faction()));
                    assert_eq!(previous.2.distance_to(cell), 1);
                    self.captured += usize::from(owner == ai.country);
                    self.revision += 1;
                }
            }
            previous.2 = unit.position();
            let supply = state.unit_supply_status(id).unwrap();
            assert!(supply.stock <= supply.capacity);
            *stocks.entry(owner).or_default() += u64::from(supply.stock);
            if tick.is_multiple_of(4) {
                *self.consumed.entry(owner).or_default() += u64::from(supply.last_consumed);
            }
        }
        assert_eq!(self.roster.len(), state.units().len());
        assert_eq!(self.revision, state.control_revision(), "tick {tick}");
        for (owner, local) in stocks {
            let country = state.country(owner).unwrap();
            let production = state.production_report(owner).unwrap();
            let consumed = self.consumed.get(&owner).copied().unwrap_or_default();
            assert_eq!(production.assigned, 4);
            assert!(!state.country_automatic_conversion(owner));
            assert_eq!(
                32000 + production.total_produced,
                country.national_supply + country.delivered_supply()
            );
            assert_eq!(4280 + country.delivered_supply(), local + consumed);
            if matches!(tick, 96 | 384 | 1440 | 2880) {
                println!(
                    "tick={tick} {:?} produced={} stock={} delivered={} consumed={consumed} local={local} personnel_losses={}",
                    country.faction,
                    production.total_produced,
                    country.national_supply,
                    country.delivered_supply(),
                    state.country_personnel_losses(owner)
                );
            }
        }
    }

    pub(super) fn finish(mut self, state: &GameState, passive_player: bool) {
        let ai = state.opponent().unwrap();
        let work = state.work_diagnostics();
        let attacks = state
            .combats()
            .filter(|c| c.attacking_faction() == ai.faction)
            .count();
        let advances = state
            .combats()
            .filter(|c| c.attacking_faction() == ai.faction)
            .map(|c| c.advanced_attackers().len())
            .sum::<usize>();
        let n = self.samples.len();
        self.samples.sort_unstable();
        println!(
            "AI {:?} ticks={n} median_ns={} p95_ns={} max_ns={} reviews={} submissions={} max_per_tick={} peak_backlog={} movement_searches={} offensive_paths={} defence_routes={} topology_rebuilds={}",
            ai.faction,
            self.samples[n / 2],
            self.samples[(n * 95).div_ceil(100) - 1],
            self.samples[n - 1],
            ai.reviews,
            ai.submissions,
            self.max_submissions,
            self.peak_backlog,
            work.movement_searches,
            work.offensive_path_requests,
            work.defensive_routes,
            work.front_topology_rebuilds
        );
        println!(
            "AI {:?} Army={:?} max_occupied={} max_held_reserve={} max_admitted={} battalion_steps={} first_contact={:?} combat_ticks={} attacks={attacks} combat_advances={advances} captures={} phase={:?}",
            ai.faction,
            ai.army,
            self.max_occupied,
            self.max_reserves,
            self.max_participants,
            self.steps,
            self.first_contact,
            self.combat_ticks,
            self.captured,
            ai.phase
        );
        let hqs = state
            .units()
            .filter(|u| u.role() == UnitRole::Headquarters)
            .map(|u| u.id())
            .collect::<BTreeSet<_>>();
        let mut assigned = BTreeSet::new();
        for formation in state.oob().formations() {
            if let Some(id) = formation.hq_unit() {
                assert!(assigned.insert(id), "duplicate HQ {id}");
            }
        }
        assert_eq!(assigned, hqs);
        assert_eq!(
            state
                .oob()
                .formations()
                .filter(|f| f.kind() == FormationKind::Army && f.faction() == ai.faction)
                .count(),
            1
        );
        assert!(ai.reviews > 0 && ai.reviews < n as u64);
        assert!(self.steps > 0);
        assert!(self.max_occupied > 0 && self.max_reserves > 0);
        assert!(self.max_participants > 0);
        assert!(self.combat_ticks > 0);
        if passive_player {
            assert!(attacks > 0);
        }
    }
}
