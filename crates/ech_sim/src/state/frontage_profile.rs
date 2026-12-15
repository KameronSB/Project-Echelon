//! Opt-in release measurement of the real tick path on the installed V3 map.
//! No timer, profile buffer or observer exists in ordinary builds.
use super::{CombatStatus, FactionId, GameState};
use crate::{
    FrontageDemo, RiverCrossingRules, RiverCrossings, build_northern_italy_free_play,
    prepare_frontage_demo,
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
        "{label},n={n},mean_ns={},median_ns={},p95_ns={},max_ns={}",
        samples.iter().sum::<u128>() / n as u128,
        samples[(n - 1) / 2],
        samples[(95 * n).div_ceil(100) - 1],
        samples[n - 1]
    );
}

#[test]
#[ignore = "release stage timings on the actual Northern Italy V3 package"]
fn free_play_frontage_stage_profile() {
    use TickStage::*;
    let folder = std::env::var_os("ECH_V3_ASSET_DIR").unwrap();
    let data = ImportedMap::load(std::path::Path::new(&folder)).unwrap();
    let rivers =
        RiverCrossings::from_imported(&data.rivers, &data.map, RiverCrossingRules::v1()).unwrap();
    let fresh = build_northern_italy_free_play(data.map, rivers).unwrap();
    for (case, demo) in [
        ("Milan", Some(FrontageDemo::Milan)),
        ("Rejoin", Some(FrontageDemo::Rejoin)),
        ("Breakthrough", Some(FrontageDemo::Breakthrough)),
        ("AI-B", None),
    ] {
        let mut initial = fresh.clone();
        if let Some(demo) = demo {
            prepare_frontage_demo(&mut initial, demo).unwrap();
        } else {
            initial.enable_free_play_opponent(FactionId::SideA).unwrap();
        }
        let first = initial.clock().elapsed().value() + 1;
        let mut reference = initial.clone();
        reference.advance_ticks(385 - first);
        let mut frames = Vec::new();
        for repeat in 1..=3 {
            let mut state = initial.clone();
            let work = state.work_diagnostics();
            let mut battle_ticks = 0;
            let mut pocket_ticks = 0;
            for _ in first..=384 {
                state.work_diagnostics.stage_ns = Some([0; 7]);
                let start = Instant::now();
                state.advance_one_tick_detailed();
                let total = start.elapsed().as_nanos();
                frames.push((total, state.work_diagnostics.stage_ns.take().unwrap()));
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
            }
            assert!(
                state == reference,
                "profile diverged in {case} run {repeat}"
            );
            let w = state.work_diagnostics().since(work);
            if repeat == 1 {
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
            }
        }
        report("Tick", frames.iter().map(|f| f.0).collect());
        for stage in [Topology, Army, Offensive, Defence, Ai, Movement, Combat] {
            report(
                &format!("{stage:?}"),
                frames.iter().map(|f| f.1[stage as usize]).collect(),
            );
        }
    }
}
