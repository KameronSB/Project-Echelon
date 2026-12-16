//! Opt-in release measurement of the real tick path on the installed V3 map.
//! No timer, profile buffer or observer exists in ordinary builds.
use super::{CombatStatus, FactionId, GameState};
use crate::{
    FrontageDemo, RiverCrossingRules, RiverCrossings, SimulationWorkDiagnostics,
    build_northern_italy_free_play, prepare_frontage_demo,
};
use ech_core::imported_map::ImportedMap;
use std::time::Instant;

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

#[derive(Clone, Copy)]
enum ProfileActivity {
    Combat,
    Missions(usize),
}

fn measure(case: &str, initial: GameState, expected: ProfileActivity) {
    use TickStage::*;
    let first = initial.clock().elapsed().value() + 1;
    let mut reference = initial.clone();
    // Hash the full sequence outside the timed replays. Comparing this
    // value between builds catches even a transient authority change.
    let mut trace = blake3::Hasher::new();
    for _ in first..=384 {
        reference.advance_one_tick();
        let frozen = crate::FrozenSimulation::capture(&reference).unwrap();
        trace.update(frozen.canonical_digest().unwrap().as_bytes());
    }
    println!("trace={case},blake3={}", trace.finalize());
    let mut frames = Vec::new();
    for repeat in 1..=3 {
        let mut state = initial.clone();
        let work = state.work_diagnostics();
        let mut previous_work = work;
        let mut battle_ticks = 0;
        let mut pocket_ticks = 0;
        let mut mission_ticks = 0;
        let mut peak_missions = 0;
        let mut mission_route_ticks = 0;
        for tick in first..=384 {
            state.work_diagnostics.stage_ns = Some([0; 7]);
            let start = Instant::now();
            state.advance_one_tick_detailed();
            let elapsed_ns = start.elapsed().as_nanos();
            let stages_ns = state.work_diagnostics.stage_ns.take().unwrap();
            let current_work = state.work_diagnostics();
            frames.push(TickSample {
                repeat,
                tick,
                elapsed_ns,
                stages_ns,
                work: current_work.since(previous_work),
            });
            previous_work = current_work;
            battle_ticks +=
                usize::from(state.combats().any(|c| c.status() == CombatStatus::Active));
            pocket_ticks += usize::from(state.front_line_orders().any(|line| {
                state
                    .committed_frontage_topology(line.id())
                    .is_some_and(|t| {
                        t.components
                            .iter()
                            .any(|c| c.kind == crate::FrontComponentKind::Closed)
                    })
            }));
            if matches!(expected, ProfileActivity::Missions(_)) {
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
        assert!(w.movement_searches > 0, "no route searches: {case}");
        match expected {
            ProfileActivity::Combat => assert!(battle_ticks > 0, "no battles: {case}"),
            ProfileActivity::Missions(minimum) => assert!(
                peak_missions >= minimum && mission_route_ticks > 0,
                "unexercised missions: {case}, peak {peak_missions}, routes {mission_route_ticks} ticks"
            ),
        }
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
                "case={case},ticks={first}..384,battle_ticks={battle_ticks},pocket_ticks={pocket_ticks},control_delta={},rebuilds={},splits={},merges={},army_reviews={},offensive_reviews={},defensive_reviews={}",
                state.control_revision() - initial.control_revision(),
                w.front_topology_rebuilds,
                w.front_topology_splits,
                w.front_topology_merges,
                w.army_reconsiderations,
                w.offensive_plans_reconsidered,
                w.defensive_reconsiderations
            );
            if matches!(expected, ProfileActivity::Missions(_)) {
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
    for stage in [Topology, Army, Offensive, Defence, Ai, Movement, Combat] {
        report(
            &format!("{stage:?}"),
            frames.iter().map(|f| f.stages_ns[stage as usize]).collect(),
        );
    }
    report_tail(case, &mut frames);
}
