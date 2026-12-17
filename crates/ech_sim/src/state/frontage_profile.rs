//! Opt-in release measurement of the real tick path on the installed V3 map.
//! No timer, profile buffer or observer exists in ordinary builds.
use super::{FactionId, GameState};
use crate::{
    ForcePosture, FrontageDemo, RiverCrossingRules, RiverCrossings, SimulationWorkDiagnostics,
    StrengthWork, build_northern_italy_free_play, prepare_frontage_demo,
};
use ech_core::imported_map::ImportedMap;
use std::io::Write;
use std::time::Instant;

mod scale;

#[derive(Clone, Copy, Debug)]
pub(super) enum TickStage {
    Topology,
    Army,
    Offensive,
    Defence,
    Ai,
    Movement,
    Combat,
}

impl GameState {
    pub(super) fn stage_start(&self) -> Option<(u128, Instant)> {
        let frame = self.work_diagnostics.stage_ns.as_ref()?;
        Some((frame.iter().sum(), Instant::now()))
    }

    /// Exclude nested stages, e.g. a parent's projection during child preparation
    /// or a new delegation admitted during the country review.
    pub(super) fn stage_end(&mut self, timer: Option<(u128, Instant)>, stage: TickStage) {
        if let Some((before, start)) = timer {
            let elapsed = start.elapsed().as_nanos();
            let frame = self.work_diagnostics.stage_ns.as_mut().unwrap();
            let nested = frame.iter().sum::<u128>() - before;
            frame[stage as usize] += elapsed.saturating_sub(nested);
        }
    }
}

fn report(label: &str, mut samples: Vec<u128>) {
    samples.sort_unstable();
    let n = samples.len();
    println!(
        "{label},n={n},mean_ns={},median_ns={},p95_ns={},p99_ns={},max_ns={}",
        samples.iter().sum::<u128>() / n as u128,
        samples[(n - 1) / 2],
        samples[(95 * n).div_ceil(100) - 1],
        samples[(99 * n).div_ceil(100) - 1],
        samples[n - 1]
    );
}

#[test]
#[ignore = "release stage timings on the actual Northern Italy V3 package"]
fn free_play_frontage_stage_profile() {
    let fresh = installed_game();
    for (case, demo) in [
        ("Milan", Some(FrontageDemo::Milan)),
        ("Rejoin", Some(FrontageDemo::Rejoin)),
        ("Breakthrough", Some(FrontageDemo::Breakthrough)),
        ("AI-B", None),
        ("AI-A", None),
    ] {
        let mut initial = fresh.clone();
        if let Some(demo) = demo {
            prepare_frontage_demo(&mut initial, demo).unwrap();
        } else {
            initial
                .enable_free_play_opponent(if case == "AI-A" {
                    FactionId::SideB
                } else {
                    FactionId::SideA
                })
                .unwrap();
        }
        measure(case, initial, ProfileActivity::Combat);
    }
}

fn installed_game() -> GameState {
    let folder = std::env::var_os("ECH_V3_ASSET_DIR").unwrap();
    let data = ImportedMap::load(std::path::Path::new(&folder)).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    build_northern_italy_free_play(data.map, rivers).unwrap()
}

struct TickSample {
    repeat: u32,
    tick: u64,
    elapsed_ns: u128,
    stages_ns: [u128; 7],
    work: SimulationWorkDiagnostics,
    battles: usize,
    routes: usize,
    front_pending: usize,
    hq_pending: usize,
    commander_pending: usize,
    strength_work: StrengthWork,
    strength_reads: usize,
    strength_read_ns: u128,
}

fn report_tail(case: &str, frames: &mut [TickSample]) {
    use TickStage::*;
    frames.sort_unstable_by_key(|f| (std::cmp::Reverse(f.elapsed_ns), f.repeat, f.tick));
    for sample in frames.iter().take(8) {
        let stage = |key: TickStage| sample.stages_ns[key as usize];
        let other = sample
            .elapsed_ns
            .saturating_sub(sample.stages_ns.iter().sum());
        let work = sample.work;
        println!(
            "tail={case},repeat={},tick={},total_ns={},topology_ns={},army_ns={},offensive_ns={},defence_ns={},ai_ns={},movement_ns={},combat_ns={},other_ns={},projections={},candidate_paths={},boundary_edges={},frontier_writes={},rebuilds={},splits={},merges={},movement_searches={},movement_nodes={},army_reviews={},offensive_groups={},offensive_reviews={},defensive_reviews={},defensive_cells={}",
            sample.repeat,
            sample.tick,
            sample.elapsed_ns,
            stage(Topology),
            stage(Army),
            stage(Offensive),
            stage(Defence),
            stage(Ai),
            stage(Movement),
            stage(Combat),
            other,
            work.front_line_projections,
            work.front_line_candidate_paths,
            work.front_topology_boundary_edges,
            work.front_topology_frontier_writes,
            work.front_topology_rebuilds,
            work.front_topology_splits,
            work.front_topology_merges,
            work.movement_searches,
            work.movement_nodes_visited,
            work.army_reconsiderations,
            work.offensive_candidate_groups,
            work.offensive_plans_reconsidered,
            work.defensive_reconsiderations,
            work.defensive_cells_assessed,
        );
    }
}

/// Grow concurrent fronts in *one* Free Play world. Same roster, map,
/// distribution network and defenders in each run. No idle filler units.
#[test]
#[ignore = "release active-front scaling on the actual Northern Italy V3 package"]
fn free_play_frontage_active_scaling() {
    let fresh = installed_game();
    let actor = fresh.unique_country_for_faction(FactionId::SideA).unwrap();
    let other = fresh.unique_country_for_faction(FactionId::SideB).unwrap();
    for count in [1, 3, 5] {
        let mut initial = fresh.clone();
        for (owner, rows) in [
            (110, -3..=2),
            (130, -8..=-4),
            (140, 3..=7),
            (112, -12..=-9),
            (115, 8..=12),
        ]
        .into_iter()
        .take(count)
        {
            crate::free_play::attack(&mut initial, actor, crate::FormationId::new(owner), rows)
                .unwrap();
        }
        assert_eq!(initial.front_line_orders().len(), count);
        // An unopposed short objective can go quiet after its first review.
        // Contest the central sector with the same B orders in every run.
        for unit_id in
            initial.effective_operational_manoeuvre_battalion_ids(crate::FormationId::new(210))
        {
            let result = initial
                .apply_country_command(
                    other,
                    &crate::GameCommand::IssueAdvanceTo {
                        unit_id,
                        destination: ech_core::MicroHexCoord::new(0, -2),
                        append: false,
                    },
                )
                .unwrap();
            assert!(matches!(
                result,
                crate::CommandResult::DestinationIntentSet { .. }
            ));
        }
        measure(&format!("Fronts-{count}"), initial, ProfileActivity::Combat);
    }
}

#[test]
#[ignore = "release timings for admitted new missions and both V3 national grants"]
fn free_play_frontage_v3() {
    let fresh = installed_game();
    for (case, demo, minimum) in [
        ("V3-Reduce", FrontageDemo::ReducePocket, 1),
        ("V3-Rejoin", FrontageDemo::ContestLink, 1),
        ("V3-Dual", FrontageDemo::DualPockets, 2),
    ] {
        let mut initial = fresh.clone();
        prepare_frontage_demo(&mut initial, demo).unwrap();
        measure(case, initial, ProfileActivity::Missions(minimum));
    }
    for (case, player) in [("V3-AI-A", FactionId::SideB), ("V3-AI-B", FactionId::SideA)] {
        let mut initial = fresh.clone();
        initial.enable_free_play_opponent_v3(player).unwrap();
        measure(case, initial, ProfileActivity::Missions(1));
    }
}

#[test]
#[ignore = "release timings for both V3.1 national grants on the installed map"]
fn free_play_frontage_v31() {
    let fresh = installed_game();
    for (case, player) in [
        ("V31-AI-A", FactionId::SideB),
        ("V31-AI-B", FactionId::SideA),
    ] {
        let mut initial = fresh.clone();
        initial
            .enable_free_play_opponent_v31(player, ForcePosture::Balanced)
            .unwrap();
        measure_until(case, initial, ProfileActivity::National, 576);
    }
}

#[derive(Clone, Copy)]
enum ProfileActivity {
    Combat,
    ConcurrentCombat(usize),
    Missions(usize),
    National,
}

fn observe_strength_reads(state: &GameState) -> (usize, u128) {
    let mut owners = [None; 16];
    for (owner, line) in owners.iter_mut().zip(state.front_line_orders()) {
        *owner = Some(line.commanding_formation());
    }
    let mut reads = 0;
    let start = Instant::now();
    for owner in owners.into_iter().flatten() {
        std::hint::black_box(state.strength_report(owner));
        reads += 1;
    }
    (reads, start.elapsed().as_nanos())
}

fn measure(case: &str, initial: GameState, expected: ProfileActivity) {
    measure_until(case, initial, expected, 384);
}

fn measure_until(case: &str, initial: GameState, expected: ProfileActivity, last: u64) {
    use TickStage::*;
    if std::env::var("ECH_V31_PROFILE_CASE").is_ok_and(|selected| selected != case) {
        return;
    }
    let first = initial.clock().elapsed().value() + 1;
    let mut reference = initial.clone();
    // Hash the full sequence outside the timed replays. Comparing this
    // value between builds catches even a transient authority change.
    let mut trace = blake3::Hasher::new();
    let mut authority = Vec::new();
    for tick in (first - 1)..=last {
        if tick >= first {
            reference.advance_one_tick();
        }
        let frozen = crate::FrozenSimulation::capture(&reference).unwrap();
        let digest = frozen.canonical_digest().unwrap();
        // Keep the existing trace hash comparable to previous profiles.
        if tick >= first {
            trace.update(digest.as_bytes());
        }
        authority.push(format!("{tick} {digest}"));
    }
    println!("trace={case},blake3={}", trace.finalize());
    let mut frames = Vec::new();
    let mut expected_strength_work = None;
    for repeat in 1..=3 {
        let mut state = initial.clone();
        let work = state.work_diagnostics();
        let mut previous_work = work;
        let mut battle_ticks = 0;
        let mut pocket_ticks = 0;
        let mut mission_ticks = 0;
        let mut peak_missions = 0;
        let mut mission_route_ticks = 0;
        let mut peak_battles = 0;
        let mut peak_battle_sectors = 0;
        let mut peak_front_pending = 0;
        let mut peak_hq_pending = 0;
        let mut peak_commander_pending = 0;
        let mut previous_strength = state.strength_work();
        let initial_strength = previous_strength;
        for tick in first..=last {
            state.work_diagnostics.stage_ns = Some([0; 7]);
            let start = Instant::now();
            state.advance_one_tick_detailed();
            let elapsed_ns = start.elapsed().as_nanos();
            let stages_ns = state.work_diagnostics.stage_ns.take().unwrap();
            let current_work = state.work_diagnostics();
            let battles = state.active_combat_ids.len();
            let routes = state.active_movement_order_ids().len();
            let front_pending = state.pending_front_line_reconciliation.len();
            let hq_pending = state.pending_headquarters_positioning.len();
            let commander_pending = state.intelligence_diagnostics().backlog;
            let strength_work = state.strength_work();
            let (strength_reads, strength_read_ns) = observe_strength_reads(&state);
            assert_eq!(state.strength_work(), strength_work);
            let strength_delta = StrengthWork {
                assessments: strength_work.assessments - previous_strength.assessments,
                sector_reads: strength_work.sector_reads - previous_strength.sector_reads,
                cells_read: strength_work.cells_read - previous_strength.cells_read,
                units_read: strength_work.units_read - previous_strength.units_read,
                roster_nodes: strength_work.roster_nodes - previous_strength.roster_nodes,
                opportunity_checks: strength_work.opportunity_checks
                    - previous_strength.opportunity_checks,
                donor_checks: strength_work.donor_checks - previous_strength.donor_checks,
                pending: strength_work.pending,
                peak_pending: strength_work.peak_pending,
            };
            previous_strength = strength_work;
            frames.push(TickSample {
                repeat,
                tick,
                elapsed_ns,
                stages_ns,
                work: current_work.since(previous_work),
                battles,
                routes,
                front_pending,
                hq_pending,
                commander_pending,
                strength_work: strength_delta,
                strength_reads,
                strength_read_ns,
            });
            previous_work = current_work;
            battle_ticks += usize::from(battles > 0);
            peak_battles = peak_battles.max(battles);
            if let ProfileActivity::ConcurrentCombat(_) = expected {
                let sectors = state
                    .active_combat_ids
                    .iter()
                    .map(|id| (state.combats[id].target().r() + 3).div_euclid(9))
                    .collect::<std::collections::BTreeSet<_>>();
                peak_battle_sectors = peak_battle_sectors.max(sectors.len());
            }
            peak_front_pending = peak_front_pending.max(front_pending);
            peak_hq_pending = peak_hq_pending.max(hq_pending);
            peak_commander_pending = peak_commander_pending.max(commander_pending);
            pocket_ticks += usize::from(state.front_line_orders().any(|line| {
                state
                    .committed_frontage_topology(line.id())
                    .is_some_and(|t| {
                        t.components
                            .iter()
                            .any(|c| c.kind == crate::FrontComponentKind::Closed)
                    })
            }));
            if matches!(
                expected,
                ProfileActivity::Missions(_) | ProfileActivity::National
            ) {
                let active = state
                    .frontage_missions()
                    .filter(|m| m.status == crate::FrontageMissionStatus::Active)
                    .count();
                mission_ticks += usize::from(active > 0);
                peak_missions = peak_missions.max(active);
                mission_route_ticks += usize::from(state.frontage_missions().any(|mission| {
                    mission.participants.iter().any(|unit| {
                        state.order(*unit).is_some_and(|order| {
                            order.source()
                                == (crate::MovementPlanSource::FrontageMission {
                                    mission: mission.id,
                                })
                                && order.status().is_active()
                        })
                    })
                }));
            }
        }
        assert!(
            state == reference,
            "profile diverged in {case} run {repeat}"
        );
        let w = state.work_diagnostics().since(work);
        if !matches!(expected, ProfileActivity::ConcurrentCombat(_)) {
            assert!(w.movement_searches > 0, "no route searches: {case}");
        }
        match expected {
            ProfileActivity::Combat => assert!(battle_ticks > 0, "no battles: {case}"),
            ProfileActivity::ConcurrentCombat(minimum) => assert!(
                peak_battle_sectors >= minimum,
                "expected at least {minimum} concurrent battle sectors: {case} reached {peak_battle_sectors}"
            ),
            ProfileActivity::Missions(minimum) => assert!(
                peak_missions >= minimum && mission_route_ticks > 0,
                "unexercised missions: {case}, peak {peak_missions}, routes {mission_route_ticks} ticks"
            ),
            ProfileActivity::National => {
                let opponent = state.opponent().unwrap();
                assert_eq!(opponent.version, 4);
                assert!(opponent.reviews > 0 && opponent.submissions > 0);
                assert!(state.strength_work().assessments > initial_strength.assessments);
            }
        }
        let strength = state.strength_work();
        assert!(
            expected_strength_work.is_none_or(|expected| strength == expected),
            "strength refreshes diverged in {case} run {repeat}"
        );
        expected_strength_work = Some(strength);
        if repeat == 1 {
            println!(
                "work={case},movement_searches={},movement_nodes={},defensive_routes={},front_routes={},offensive_paths={},offensive_reused={},unchanged_inputs={},offensive_revisions={},projections={},discoveries={}",
                w.movement_searches,
                w.movement_nodes_visited,
                w.defensive_routes,
                w.front_line_routes,
                w.offensive_path_requests,
                w.offensive_route_proposals_reused,
                w.offensive_inputs_unchanged,
                w.offensive_planner_revisions,
                w.front_line_projections,
                w.front_topology_discoveries
            );
            println!(
                "case={case},ticks={first}..{last},battle_ticks={battle_ticks},peak_battles={peak_battles},peak_battle_sectors={peak_battle_sectors},pocket_ticks={pocket_ticks},control_delta={},rebuilds={},splits={},merges={},army_reviews={},offensive_reviews={},defensive_reviews={}",
                state.control_revision() - initial.control_revision(),
                w.front_topology_rebuilds,
                w.front_topology_splits,
                w.front_topology_merges,
                w.army_reconsiderations,
                w.offensive_plans_reconsidered,
                w.defensive_reconsiderations
            );
            println!(
                "backlog={case},peak_front={peak_front_pending},end_front={},peak_hq={peak_hq_pending},end_hq={},peak_commander={peak_commander_pending},end_commander={}",
                state.pending_front_line_reconciliation.len(),
                state.pending_headquarters_positioning.len(),
                state.intelligence_diagnostics().backlog,
            );
            println!(
                "strength={case},assessments={},sectors={},cells={},units={},roster_nodes={},opportunity_checks={},donor_checks={},peak_pending={},end_pending={}",
                strength.assessments - initial_strength.assessments,
                strength.sector_reads - initial_strength.sector_reads,
                strength.cells_read - initial_strength.cells_read,
                strength.units_read - initial_strength.units_read,
                strength.roster_nodes - initial_strength.roster_nodes,
                strength.opportunity_checks - initial_strength.opportunity_checks,
                strength.donor_checks - initial_strength.donor_checks,
                strength.peak_pending,
                strength.pending,
            );
            if matches!(
                expected,
                ProfileActivity::Missions(_) | ProfileActivity::National
            ) {
                let (reviews, submissions) = state
                    .opponent()
                    .map_or((0, 0), |p| (p.reviews, p.submissions));
                println!(
                    "missions={case},active_ticks={mission_ticks},peak_active={peak_missions},with_routes={mission_route_ticks},national_reviews={reviews},national_submissions={submissions}"
                );
            }
        }
    }
    report("Tick", frames.iter().map(|f| f.elapsed_ns).collect());
    let active_ticks = frames
        .iter()
        .filter(|frame| frame.battles > 0 || frame.routes > 0)
        .map(|frame| frame.elapsed_ns)
        .collect::<Vec<_>>();
    if !active_ticks.is_empty() {
        report("Active tick", active_ticks);
    }
    let strength_reads = frames
        .iter()
        .filter(|sample| sample.strength_reads != 0)
        .map(|sample| sample.strength_read_ns)
        .collect::<Vec<_>>();
    if !strength_reads.is_empty() {
        report("Strength cache read batch", strength_reads);
    }
    for stage in [Topology, Army, Offensive, Defence, Ai, Movement, Combat] {
        report(
            &format!("{stage:?}"),
            frames.iter().map(|f| f.stages_ns[stage as usize]).collect(),
        );
    }
    write_profile(case, &authority, &frames);
    report_tail(case, &mut frames);
}

fn write_profile(case: &str, authority: &[String], frames: &[TickSample]) {
    let Some(directory) = std::env::var_os("ECH_V31_PROFILE_OUTPUT") else {
        return;
    };
    let directory = std::path::PathBuf::from(directory);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(
        directory.join(format!("{case}.digests")),
        authority.join("\n"),
    )
    .unwrap();
    let mut rows = std::io::BufWriter::new(
        std::fs::File::create(directory.join(format!("{case}.csv"))).unwrap(),
    );
    writeln!(
        rows,
        "repeat,tick,total_ns,topology_ns,army_ns,offensive_ns,defence_ns,ai_ns,movement_ns,combat_ns,battles,routes,front_pending,hq_pending,commander_pending,searches,nodes,projections,offensive_reviews,defensive_reviews,army_reviews,strength_assessments,strength_sectors,strength_cells,strength_units,strength_roster_nodes,strength_opportunity_checks,strength_donor_checks,strength_pending,strength_peak_pending,strength_reads,strength_read_ns"
    )
    .unwrap();
    for f in frames {
        let [topology, army, offensive, defence, ai, movement, combat] = f.stages_ns;
        write!(
            rows,
            "{},{},{},{topology},{army},{offensive},{defence},{ai},{movement},{combat},{},{},{},{},{},{},{},{},{},{},{}",
            f.repeat,
            f.tick,
            f.elapsed_ns,
            f.battles,
            f.routes,
            f.front_pending,
            f.hq_pending,
            f.commander_pending,
            f.work.movement_searches,
            f.work.movement_nodes_visited,
            f.work.front_line_projections,
            f.work.offensive_plans_reconsidered,
            f.work.defensive_reconsiderations,
            f.work.army_reconsiderations,
        )
        .unwrap();
        writeln!(
            rows,
            ",{},{},{},{},{},{},{},{},{},{},{}",
            f.strength_work.assessments,
            f.strength_work.sector_reads,
            f.strength_work.cells_read,
            f.strength_work.units_read,
            f.strength_work.roster_nodes,
            f.strength_work.opportunity_checks,
            f.strength_work.donor_checks,
            f.strength_work.pending,
            f.strength_work.peak_pending,
            f.strength_reads,
            f.strength_read_ns,
        )
        .unwrap();
    }
    rows.flush().unwrap();
}
