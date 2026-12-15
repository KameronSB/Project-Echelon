//! Reproduce an Army offensive in Free Play without sending the other side
//! orders. The clock stays paused between explicit fixed-tick batches.
use super::*;
use crate::{combat::CombatPanelState, simulation::PresentationInvalidations};
use ech_sim::{CombatStatus, OffensiveExecutionPhase as Phase, OffensivePlan};

const END: u64 = 384;

#[derive(Resource, Default)]
pub(super) struct Trace {
    until: u64,
    settle_frames: u8,
    opening_control: u64,
    opening_geometry: Vec<(ech_sim::FrontLineOrderId, Option<u64>)>,
    captured: bool,
    projected: bool,
    battle: bool,
    event: Vec<&'static str>,
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Trace>().add_systems(PreUpdate, drive);
}

pub(super) fn objective() -> Vec<MicroHexCoord> {
    // The last point is the loaded V3 Milan anchor, global cell 9654050.
    (-6..=-3).map(|r| MicroHexCoord::new(10, r)).collect()
}

fn plan(state: &GameState) -> &OffensivePlan {
    let army = case::unique(state, FactionId::SideA, FormationKind::Army);
    let line = state.front_line_order_for_formation(army).unwrap();
    state.offensive_plan_for_source(line.id()).unwrap()
}

/// Drive before Update, after First has cleared the frame's presentation
/// invalidations. Stop on actual events so even a brief battle can render.
fn drive(world: &mut World) {
    let mut trace = world.resource_mut::<Trace>();
    if trace.settle_frames > 0 {
        trace.settle_frames -= 1;
        return;
    }
    if trace.until == 0 || !trace.event.is_empty() {
        return;
    }
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    world.resource_scope(|world, mut trace: Mut<Trace>| {
        world.resource_mut::<CombatPanelState>().close();
        for _ in 0..8 {
            if game(world).clock().elapsed().value() >= trace.until {
                trace.until = 0;
                break;
            }
            let outcome = world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            world
                .resource_mut::<PresentationInvalidations>()
                .mark_units(outcome.changed_units());
            let state = game(world);
            if !trace.captured && state.control_revision() != trace.opening_control {
                trace.captured = true;
                trace.event.push("territory");
            }
            if trace.captured
                && !trace.projected
                && trace.opening_geometry.iter().any(|&(source, generation)| {
                    state.committed_frontage_topology(source).is_some()
                        && state.front_line_effective_generation(source) != generation
                })
            {
                trace.projected = true;
                trace.event.push("reprojection");
            }
            if !trace.battle {
                let battle = state
                    .combats()
                    .find(|combat| combat.status() == CombatStatus::Active)
                    .map(|combat| combat.id());
                if let Some(id) = battle {
                    trace.battle = true;
                    trace.event.push("battle");
                    world.resource_mut::<CombatPanelState>().select(id);
                }
            }
            if !trace.event.is_empty() {
                break;
            }
        }
    });
}

fn record(world: &mut World, stage: &str) {
    let state = game(world);
    let tick = state.clock().elapsed().value();
    let master = plan(state);
    let progress = state.operational_progress(master.id).unwrap();
    let delegation = state.army_delegation(master.source).unwrap();
    assert_eq!(delegation.child_objectives.len(), 2);
    assert!(master.execution.participants.is_empty());
    let mut admitted = 0;
    for (&corps, &id) in &delegation.child_objectives {
        let child = state.offensive_plan(id).unwrap();
        assert_eq!(child.owner, corps);
        assert_eq!(delegation.children.get(&corps), Some(&child.source));
        if stage == "execute" {
            assert_eq!(child.execution.phase, Phase::Active);
            assert!(!child.execution.participants.is_empty());
        }
        admitted += child.execution.participants.len();
        eprintln!(
            "Milan {tick} {stage} Corps {corps} source {:?} plan {id:?} {:?} roster {} generation {:?}",
            child.source,
            child.execution.phase,
            child.execution.participants.len(),
            state.front_line_effective_generation(child.source)
        );
    }
    if matches!(stage, "planned" | "execute") {
        assert_eq!(progress.participants, admitted);
        assert_eq!(admitted, if stage == "planned" { 0 } else { 25 });
    }
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    eprintln!(
        "Milan {tick} {stage} Army {:?} {} control {} generation {:?} digest {}\n{progress:?}",
        master.execution.phase,
        progress.reason.label(),
        state.control_revision(),
        state.front_line_effective_generation(master.source),
        digest(world)
    );
    capture_frame(world, &format!("milan-{tick:03}-{stage}"));
    // Let Bevy extract the requested screenshot before the next tick batch.
    world.resource_mut::<Trace>().settle_frames = 2;
}

pub(super) fn advance(world: &mut World, step: u8) -> bool {
    use ToolbarAction as A;
    if !world.resource::<Trace>().event.is_empty() {
        let events = std::mem::take(&mut world.resource_mut::<Trace>().event);
        record(world, &events.join("-"));
        return false;
    }
    if world.resource::<Trace>().until != 0 {
        return false;
    }
    let state = game(world);
    let master = plan(state);
    match step {
        23 => {
            assert_eq!(master.objective_cells, objective());
            assert_eq!(master.execution.phase, Phase::Planned);
            assert_eq!(
                master.execution.posture,
                ech_sim::OffensivePosture::Aggressive
            );
            assert_eq!(
                master.execution.reserve_policy,
                ech_sim::OffensiveReservePolicy::Percent10
            );
            record(world, "planned");
        }
        24 => return action(world, A::ExecuteOffensive),
        25 => {
            assert_eq!(master.execution.phase, Phase::Active);
            let opening_control = state.control_revision();
            let opening_geometry = state
                .army_delegation(master.source)
                .unwrap()
                .children
                .values()
                .map(|&source| (source, state.front_line_effective_generation(source)))
                .collect();
            record(world, "execute");
            let mut trace = world.resource_mut::<Trace>();
            trace.opening_control = opening_control;
            trace.opening_geometry = opening_geometry;
            trace.until = 4;
        }
        26 => {
            assert_eq!(state.clock().elapsed().value(), 4);
            record(world, "approach");
        }
        27 => return action(world, A::PauseOffensive),
        28 => {
            assert_eq!(master.execution.phase, Phase::Paused);
            record(world, "paused");
        }
        29 => return action(world, A::ResumeOffensive),
        30 => {
            assert_eq!(master.execution.phase, Phase::Active);
            assert_eq!(state.clock().elapsed().value(), 4);
            record(world, "resumed");
            world.resource_mut::<Trace>().until = 96;
        }
        31 => {
            assert_eq!(state.clock().elapsed().value(), 96);
            record(world, "day-one");
            world.resource_mut::<Trace>().until = 112;
        }
        32 => {
            record(world, "continuation");
            world.resource_mut::<Trace>().until = END;
        }
        33 => {
            assert_eq!(state.clock().elapsed().value(), END);
            record(world, "day-four");
        }
        34 => return action(world, A::PlanSettings),
        35 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Operations));
            assert_eq!(
                state.operational_progress(master.id).unwrap().reason,
                ech_sim::ProgressReason::SplitFront
            );
            record(world, "split-front");
        }
        _ => {
            let trace = world.resource::<Trace>();
            eprintln!(
                "Project Echelon Milan route PASS. Territory changed {}, reprojected {}, battle {}.",
                trace.captured, trace.projected, trace.battle
            );
            world.write_message(AppExit::Success);
        }
    }
    true
}
