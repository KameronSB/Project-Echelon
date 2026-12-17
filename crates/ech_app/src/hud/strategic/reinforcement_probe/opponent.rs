//! Native Free Play observation through the player HUD. The probe only
//! advances the paused clock and changes presentation until optional takeover.
use super::*;
use crate::{combat::CombatPanelState, simulation::PresentationInvalidations};
use ech_sim::{CombatStatus, OpponentAction, OpponentPhase, ProgressReason};
use std::time::Instant;

#[derive(Resource, Default)]
pub(super) struct Trace {
    reload: bool,
    adaptive: bool,
    force_policy: bool,
    target: u64,
    settle: u8,
    contact: Option<u64>,
    last_step: Option<Instant>,
    intervals: Vec<u128>,
    simulation: Vec<u128>,
}

pub(super) fn install(app: &mut App) {
    app.insert_resource(Trace {
        reload: std::env::var("ECH_OPPONENT_RELOAD").as_deref() == Ok("1"),
        ..default()
    })
    .add_systems(PreUpdate, drive);
}

/// Capture only intervals following a game tick batch. Omit the idle waits,
/// screenshot requests, disk round trip and takeover from these samples.
fn drive(world: &mut World) {
    world.resource_scope(|world, mut trace: Mut<Trace>| {
        if let Some(previous) = trace.last_step.take() {
            trace.intervals.push(previous.elapsed().as_nanos());
        }
        if trace.settle > 0 {
            trace.settle -= 1;
            return;
        }
        if trace.target == 0 {
            return;
        }
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        trace.last_step = Some(Instant::now());
        let mut nanos = 0;
        for _ in 0..2 {
            let start = Instant::now();
            let outcome = world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            nanos += start.elapsed().as_nanos();
            world
                .resource_mut::<PresentationInvalidations>()
                .mark_units(outcome.changed_units());
            let state = game(world);
            let now = state.clock().elapsed().value();
            if trace.contact.is_none()
                && state.combats().any(|c| c.status() == CombatStatus::Active)
            {
                trace.contact = Some(now);
            }
            if now == trace.target {
                trace.target = 0;
                trace.settle = 2;
                break;
            }
        }
        trace.simulation.push(nanos);
    });
}

fn until(world: &mut World, target: u64) {
    assert!(target > game(world).clock().elapsed().value());
    let mut trace = world.resource_mut::<Trace>();
    trace.target = target;
    trace.settle = 2;
}

fn open_status(world: &mut World) {
    let entity = world
        .query::<(Entity, &HudAction)>()
        .iter(world)
        .find_map(|(e, a)| matches!(a, HudAction::Mission).then_some(e))
        .expect("AI status button");
    click(world, entity, MouseButton::Left, false);
}

fn record(world: &mut World, stage: &str) {
    let hud = world.resource::<HudLayout>();
    assert_eq!(hud.details(), HudDetails::Mission);
    assert!(hud.visible(HudPanel::Encounter));
    let status = world
        .query_filtered::<&Text, With<ObjectiveStatus>>()
        .single(world)
        .unwrap();
    let state = game(world);
    let tick = state.clock().elapsed().value();
    let ai = state.opponent().unwrap();
    assert!(
        status.starts_with(&format!("AI COUNTRY {}", ai.faction)),
        "{status:?}"
    );
    assert_eq!(status.as_str(), session::hud_objective_status(world));
    if let Some(posture) = state.opponent_force_posture() {
        assert!(status.contains(&posture.to_string()));
    }
    assert_eq!(
        Some(ai.faction.opposite()),
        world.resource::<SimulationResource>().player_faction()
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    state.validate_combat_indexes().unwrap();
    state.validate_movement_order_index().unwrap();
    eprintln!(
        "Opponent {tick} {stage} control={} latest={:?}\n{}",
        state.control_revision(),
        ai.history.last(),
        status.as_str()
    );
    capture_frame(world, &format!("opponent-{}-{tick:03}-{stage}", ai.faction));
}

fn battle(world: &mut World) {
    let combat = game(world)
        .combats()
        .find(|c| c.status() == CombatStatus::Active)
        .expect("first live battle");
    let id = combat.id();
    let target = crate::offensive::world_cell(game(world), combat.target()).unwrap();
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(target);
    world.resource_mut::<CombatPanelState>().select(id);
}

fn report(world: &mut World) {
    let mut trace = world.resource_mut::<Trace>();
    let describe = |values: &mut [u128]| {
        values.sort_unstable();
        let n = values.len();
        (
            n,
            values[n / 2],
            values[(95 * n).div_ceil(100) - 1],
            values[n - 1],
        )
    };
    let intervals = describe(&mut trace.intervals);
    let simulation = describe(&mut trace.simulation);
    eprintln!(
        "Project Echelon opponent PASS. First contact {:?}, reload and takeover {}. Up to two fixed ticks per stepping frame. (samples, median_ns, p95_ns, max_ns) PreUpdate intervals={intervals:?} simulation={simulation:?}",
        trace.contact, trace.reload
    );
    world.write_message(AppExit::Success);
}

pub(super) fn advance(world: &mut World, step: u8) -> bool {
    let trace = world.resource::<Trace>();
    if trace.target != 0 || trace.settle > 0 {
        return false;
    }
    let reload = trace.reload;
    let human = world.resource::<Run>().side;
    let opponent = human.opposite();
    let side_a = human == FactionId::SideA;
    let state = game(world);
    // Policies 3 and 4 keep an independent Division. It reaches first contact on a
    // different schedule, and the Army has one Corps plus a separate reserve.
    let adaptive = trace.adaptive;
    let force_policy = trace.force_policy;
    let contact = if force_policy && !side_a {
        127
    } else {
        match (adaptive, side_a) {
            (true, true) => 96,
            (true, false) => 57,
            (false, true) => 137,
            (false, false) => 88,
        }
    };
    let save = format!("Opponent {opponent} {}", std::process::id());
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    // Bypass the optional disk trip without bypassing the battle inspection.
    let step = if !reload && step >= 9 { step + 7 } else { step };
    let step = if adaptive && step >= 19 {
        step + 3
    } else {
        step
    };
    match step {
        0 => configure(world),
        1 => {
            assert_eq!(state.clock().elapsed().value(), 0);
            assert_eq!(
                state
                    .opponent()
                    .expect("enable ECH_FREE_PLAY_OPPONENT")
                    .faction,
                opponent
            );
            let policy = state.opponent().unwrap().version;
            let force = state.opponent_force_posture();
            assert_eq!(force.is_some(), policy == 4);
            if let Some(posture) = force {
                assert_eq!(posture, ech_sim::ForcePosture::Balanced);
            }
            let mut trace = world.resource_mut::<Trace>();
            trace.adaptive = policy >= 3;
            trace.force_policy = policy == 4;
            focus_boundary(world);
            open_status(world);
        }
        2 => until(world, 3),
        3 => {
            let ai = state.opponent().unwrap();
            assert!(ai.army.is_some());
            assert_eq!(ai.corps.len(), if adaptive { 1 } else { 2 });
            assert!(state.reserve_formation(ai.reserve.unwrap()).is_some());
            record(world, "commands");
            until(world, 18);
        }
        4 => {
            let source = state.opponent().unwrap().source.unwrap();
            let delegation = state.army_delegation(source).unwrap();
            assert!(
                delegation
                    .children
                    .values()
                    .all(|&line| state.defensive_operation(line).is_some())
            );
            record(world, "defence");
            until(world, if force_policy && !side_a { 110 } else { 35 });
        }
        5 => {
            let plan = state.opponent().unwrap().plan.unwrap();
            let progress = state.operational_progress(plan).unwrap();
            assert!(progress.active_lanes > 0 && progress.participants > 0);
            record(world, "offensive");
            until(world, contact);
        }
        6 => {
            assert_eq!(trace.contact, Some(contact));
            record(world, "contact");
        }
        7 => battle(world),
        8 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Battle));
            let hash = digest(world);
            eprintln!("AI {opponent} live battle tick {contact} digest {hash}");
            world.resource_mut::<Run>().digest = hash;
            capture_frame(world, &format!("opponent-{opponent}-{contact:03}-battle"));
        }
        9 => {
            save_load::open_save(world);
            save_load::probe_enter_save_name(world, &save);
        }
        10 => save_load::probe_submit_save(world),
        11 if !save_load::probe_saved_notice(world) => return false,
        11 => {
            save_load::probe_close_notice(world);
            save_load::open_load(world);
        }
        12 => return save_load::probe_select_named_load(world, &save),
        13 => save_load::probe_submit_load(world),
        14 if !save_load::probe_loaded_notice(world) => return false,
        14 => save_load::probe_close_notice(world),
        15 => {
            assert_eq!(state.clock().elapsed().value(), contact);
            assert_eq!(world.resource::<Run>().digest, digest(world));
            eprintln!(
                "AI {opponent} identical battle reload {}",
                world.resource::<Run>().digest
            );
        }
        16 => {
            world.resource_mut::<CombatPanelState>().close();
            focus_boundary(world);
            open_status(world);
        }
        17 if force_policy => {
            assert!(state.opponent_force_posture().is_some());
            assert_eq!(state.clock().elapsed().value(), contact);
            if reload {
                record(world, "reloaded");
            }
        }
        17 => {
            if reload {
                record(world, "reloaded");
            }
            until(
                world,
                if adaptive {
                    137
                } else if side_a {
                    183
                } else {
                    231
                },
            );
        }
        18 if force_policy => {
            assert!(state.combats().any(|c| c.status() == CombatStatus::Active));
            assert!(state.opponent().unwrap().submissions <= state.opponent().unwrap().reviews);
        }
        18 if adaptive => {
            let ai = state.opponent().unwrap();
            let mission = state.frontage_missions().next().expect("V3 containment");
            assert_eq!(mission.status, ech_sim::FrontageMissionStatus::Active);
            assert_eq!(mission.request.kind, ech_sim::FrontageMissionKind::Contain);
            assert_eq!(Some(mission.request.source), ai.source);
            assert_eq!(
                state.command_formation_country(mission.request.owner),
                Some(ai.country)
            );
            assert!(state.combats().any(|c| c.status() == CombatStatus::Active));
            record(world, "containment");
        }
        18 => {
            assert_eq!(state.opponent().unwrap().phase, OpponentPhase::Recover);
            record(world, "regroup");
            until(world, 295);
        }
        19 => {
            let ai = state.opponent().unwrap();
            assert!(
                ai.history
                    .iter()
                    .any(|entry| entry.action == OpponentAction::Revise)
            );
            let lead = state.opponent_lead_corps().unwrap();
            assert_eq!(
                state.opponent_corps_role(lead),
                Some(ech_sim::OpponentCorpsRole::Lead)
            );
            assert!(
                ai.corps
                    .iter()
                    .any(|&id| state.opponent_corps_role(id)
                        == Some(ech_sim::OpponentCorpsRole::Hold))
            );
            let facts = state.operational_facts(ai.plan.unwrap()).unwrap();
            assert!(facts.active_lanes == 1 && facts.engaged > 0 && facts.moving > 0);
            record(world, "renewed");
            until(world, if side_a { 329 } else { 337 });
        }
        20 if side_a => {
            let ai = state.opponent().unwrap();
            assert_eq!(
                ai.last_command.as_ref().unwrap().action,
                OpponentAction::Reinforce
            );
            assert!(
                !state
                    .reserve_formation(ai.reserve.unwrap())
                    .unwrap()
                    .committed
                    .is_empty()
            );
            record(world, "committed");
            until(world, 337);
        }
        20 => {
            assert_eq!(state.opponent().unwrap().phase, OpponentPhase::Recover);
            record(world, "secured");
            until(world, 379);
        }
        21 if side_a => {
            assert_eq!(
                state.opponent().unwrap().assessment,
                Some(ProgressReason::FailedContacts)
            );
            record(world, "failed-contacts");
        }
        21 => {
            assert_eq!(
                state
                    .opponent()
                    .unwrap()
                    .last_command
                    .as_ref()
                    .unwrap()
                    .action,
                OpponentAction::Launch
            );
            record(world, "third");
        }
        22 if reload => {
            let control = button(world, StrategicControl::Resource(ResourceKind::Country));
            click(world, control, MouseButton::Left, false);
        }
        23 if reload => {
            let entity =
                personnel_ui::opponent_takeover_button(world, opponent).expect("paused takeover");
            if !reveal(world, entity, HudPanel::Personnel) {
                return false;
            }
            capture_frame(world, &format!("opponent-{opponent}-takeover"));
            click(world, entity, MouseButton::Left, false);
        }
        24 if reload => {
            assert!(state.opponent().is_none());
            if force_policy {
                assert_eq!(state.clock().elapsed().value(), contact);
                assert!(state.opponent_force_posture().is_none());
                assert!(state.combats().any(|c| c.status() == CombatStatus::Active));
            } else if adaptive {
                assert_eq!(state.clock().elapsed().value(), 137);
                assert!(state.frontage_missions().any(|m| {
                    m.status == ech_sim::FrontageMissionStatus::Active
                        && m.request.kind == ech_sim::FrontageMissionKind::Contain
                }));
            }
            assert_eq!(
                world.resource::<SimulationResource>().player_faction(),
                Some(opponent)
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            capture_frame(world, &format!("opponent-{opponent}-manual"));
        }
        _ => report(world),
    }
    true
}
