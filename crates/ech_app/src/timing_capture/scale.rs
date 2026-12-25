//! Extension of the original 600-frame native roster script. Inputs are
//! submitted in Last for the following frame. Measure before changing inputs.
use super::{Frame, ProbeFrameComplete, TimingCapture};
use crate::{
    clock::{ClockButtonAction, ClockControl, apply_clock_button},
    counter_style::CounterContent,
    overview::{Overview, ViewOverride},
    selection::MapSelection,
    simulation::SimulationResource,
};
use bevy::{
    input::{
        mouse::{MouseScrollUnit, MouseWheel},
        touch::TouchPhase,
    },
    prelude::*,
    window::PrimaryWindow,
};
use ech_core::MicroHexCoord as Cell;
use ech_sim::{CommandResult, FactionId, GameCommand, UnitId};
use std::{
    fs::OpenOptions,
    io::{self, BufWriter, Write},
    path::Path,
    time::Instant,
};

pub(super) fn roles_enabled() -> bool {
    std::env::var("ECH_SCALE_ROLES").as_deref() == Ok("1")
}

/// Rotate nine leaves across the 20 Divisions in a row, varying contact
/// and transport slots while preserving both sides' role counts.
pub(super) fn mixed_roster(count: usize) -> Result<ech_sim::GameState, String> {
    use ech_sim::{BattalionType, MovementProfile};

    crate::personnel_ui::personnel_fixture::fixture_with_profiles(count, |division, offset| {
        let kind = match (division + offset as usize) % 9 {
            0 | 3 | 6 => BattalionType::Infantry,
            1 | 4 => BattalionType::MotorisedInfantry,
            2 => BattalionType::CavalryRecon,
            5 => BattalionType::MotorisedRecon,
            7 => BattalionType::ArmouredCarRecon,
            _ => BattalionType::LightArmour,
        };
        MovementProfile::Specialised(kind)
    })
}

#[derive(Resource, Default)]
pub(super) struct Probe {
    /// Counts creation of retained counter roots, including during warmup.
    /// This deliberately makes no claim about allocator internals.
    counter_roots: u64,
}

#[derive(Default)]
pub(super) struct Sample {
    pub(super) label: &'static str,
    zoom: f32,
    roots: u64,
    pub(super) live_entities: usize,
    moving: usize,
    battles: usize,
    selected: u32,
    admission_ns: u128,
    dense_stacks: usize,
}

pub(super) fn install(app: &mut App) {
    if std::env::var_os("ECH_SCALABILITY_SCREENSHOTS").is_some() {
        app.add_systems(
            Last,
            proof
                .before(ProbeFrameComplete)
                .run_if(crate::session::playing),
        );
    }
    app.init_resource::<Probe>()
        .add_observer(|_: On<Add<CounterContent>>, mut probe: ResMut<Probe>| {
            probe.counter_roots += 1;
        })
        .add_systems(
            Last,
            observe
                .before(ProbeFrameComplete)
                .run_if(crate::session::playing),
        );
}

/// Registered only in a separate unscored run. GPU readback, image
/// encoding and writes would otherwise contaminate the timing samples.
fn proof(world: &mut World) {
    let timing = world.resource::<TimingCapture>();
    if timing.current.is_none() {
        return;
    }
    let frame = timing.frames.len();
    let name = match frame {
        18 => "strategic",
        168 => "operational",
        318 => "tactical",
        468 => "crowded",
        494 => "crowded-pan",
        726 => "movement",
        810 => "dense",
        853 => "combat",
        _ => return,
    };
    let path = timing
        .directory
        .join(format!("proof-{frame:03}-{name}.ppm"));
    crate::hud_probe::save_screenshot(world, path);
}

fn observe(
    mut capture: ResMut<TimingCapture>,
    probe: Res<Probe>,
    overview: Res<Overview>,
    simulation: Res<SimulationResource>,
    selection: Res<MapSelection>,
    camera: Single<&Projection, With<Camera3d>>,
) {
    let Some(frame) = &mut capture.current else {
        return;
    };
    let state = simulation.state();
    frame.scale.label = overview.label();
    if let Projection::Orthographic(view) = *camera {
        frame.scale.zoom = view.scale;
    }
    frame.scale.roots = probe.counter_roots;
    frame.scale.moving = state.active_movement_order_ids().len();
    frame.scale.battles = state.combats().len();
    frame.scale.selected = selection.single_selected_unit().map_or(0, |id| id.value());
}

fn camera(world: &mut World, scale: f32) {
    world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
    if let Ok(mut projection) = world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .single_mut(world)
        && let Projection::Orthographic(camera) = &mut *projection
    {
        camera.scale = scale;
    }
}

fn pause(world: &mut World, paused: bool) {
    let mut clock = world.resource_mut::<ClockControl>();
    if clock.is_paused() != paused {
        apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
    }
}

/// All but the four columns nearest contact on each side march to stacks
/// of four. Each A lead Battalion separately closes the gap at q=0.
fn move_roster(simulation: &mut SimulationResource) -> Result<(), String> {
    // Separate from the paired Presentation V2 run. The first two members
    // of each destination stack travel strategically, the others march.
    // Leave the contact columns and subsequent live combat identical.
    let mixed = std::env::var_os("ECH_SCALE_REDEPLOY").is_some();
    move_roster_with_transport(simulation, mixed)
}

fn move_roster_with_transport(
    simulation: &mut SimulationResource,
    mixed: bool,
) -> Result<(), String> {
    let orders: Vec<_> = simulation
        .state()
        .units()
        .filter_map(|unit| {
            let from = unit.position();
            let column = from.q().abs();
            let destination = if column > 4 {
                Cell::new(((column - 1) / 4 * 4 + 2) * from.q().signum(), from.r() + 1)
            } else if from.q() == -1 {
                Cell::new(0, from.r())
            } else {
                return None;
            };
            if mixed && column > 4 && matches!(column % 4, 1 | 2) {
                return Some(GameCommand::Redeploy {
                    unit_ids: vec![unit.id()],
                    target: destination,
                    append: false,
                });
            }
            Some(GameCommand::ReplaceMovementPlan {
                unit_id: unit.id(),
                destination,
            })
        })
        .collect();
    for command in orders {
        match simulation.apply_player_command(&command) {
            Ok(CommandResult::MovementPlanReplaced { .. }) => {}
            Ok(CommandResult::GroupAreaMove(group))
                if mixed && group.assigned.len() == 1 && group.unassigned.is_empty() => {}
            other => return Err(format!("movement rejected: {command:?} {other:?}")),
        }
    }
    if mixed {
        let state = simulation.state();
        let expected = state.units().len() / 200 * 96;
        if state.redeploying_units().count() != expected {
            return Err(format!("expected {expected} active transports"));
        }
        eprintln!("Project Echelon mixed movement: {expected} strategic journeys");
    }
    Ok(())
}

#[test]
fn redeployment_profile_delivers_both_sides_to_stacks_before_contact() {
    let mut sim =
        SimulationResource::new(crate::personnel_ui::personnel_fixture::fixture(1000).unwrap());
    move_roster_with_transport(&mut sim, true).unwrap();
    assert_eq!(sim.state().redeploying_units().count(), 480);
    for _ in 0..64 {
        sim.advance_one_tick();
    }
    assert_eq!(sim.state().active_movement_order_ids().len(), 0);
    assert_eq!(fight(&mut sim).unwrap(), 240);
}

/// Count real shared cells once after arrival. All rows have an opposing
/// Battalion at q=1. Use the ordinary attack order and check admission.
fn fight(simulation: &mut SimulationResource) -> Result<usize, String> {
    let rows = (simulation.state().units().len() / 200) as i32;
    let mut dense = 0;
    for row in 0..rows {
        for column in (6..=98).step_by(4) {
            for q in [column, -column] {
                if simulation.state().occupants_at(Cell::new(q, row + 1)).len() == 4 {
                    dense += 1;
                }
            }
        }
        let command = GameCommand::IssueAttackOrder {
            attacker_ids: simulation.state().occupants_at(Cell::new(0, row)).to_vec(),
            target: Cell::new(1, row),
        };
        if !matches!(
            simulation.apply_player_command(&command),
            Ok(CommandResult::AttackOrder(_))
        ) {
            return Err(format!("combat rejected: {command:?}"));
        }
    }
    if dense != 48 * rows as usize || simulation.state().combats().len() != rows as usize {
        return Err(format!(
            "found {dense} dense stacks and {} combats for {rows} rows",
            simulation.state().combats().len()
        ));
    }
    Ok(dense)
}

pub(super) fn exercise(world: &mut World, next: usize) {
    match next {
        600..648 => {
            if next == 600 {
                pause(world, true);
                // Compare the same wheel events and projected geometry on both
                // builds, including V1's near clamp on the last inbound notch.
                world
                    .resource_mut::<crate::camera::OperationalCameraSettings>()
                    .minimum_zoom_scale = 0.3;
                camera(world, 0.4);
            }
            // Cycle through nearby A units, independent of the grouping policy.
            let rows = world.resource::<SimulationResource>().state().units().len() / 200;
            let id = UnitId::new((rows / 2 * 200 + 1 + ((next - 600) / 3) % 10) as u32);
            world
                .resource_mut::<MapSelection>()
                .select_unit(id, FactionId::SideA, false);
        }
        648..720 => {
            if let Ok(window) = world
                .query_filtered::<Entity, With<PrimaryWindow>>()
                .single(world)
            {
                world.write_message(MouseWheel {
                    window,
                    x: 0.,
                    y: if (next - 648) % 36 < 18 { -1. } else { 1. },
                    unit: MouseScrollUnit::Line,
                    phase: TouchPhase::Moved,
                });
            }
        }
        720 | 836 => {
            camera(world, if next == 720 { 0.85 } else { 0.4 });
            let start = Instant::now();
            let mut simulation = world.resource_mut::<SimulationResource>();
            let result = if next == 720 {
                move_roster(&mut simulation).map(|()| 0)
            } else {
                fight(&mut simulation)
            };
            match result {
                Ok(dense) => {
                    if let Some(frame) = &mut world.resource_mut::<TimingCapture>().current {
                        frame.scale.admission_ns = start.elapsed().as_nanos();
                        frame.scale.dense_stacks = dense;
                    }
                    pause(world, false);
                }
                Err(reason) => {
                    eprintln!("Project Echelon scalability workload failed: {reason}");
                    world.write_message(AppExit::error());
                }
            }
        }
        784 => {
            pause(world, true);
            camera(world, 0.4);
        }
        900.. => {
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

pub(super) fn write(path: &Path, frames: &[Frame]) -> io::Result<()> {
    let mut output = BufWriter::new(
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path.with_extension("scale.csv"))?,
    );
    writeln!(
        output,
        "frame,view,zoom,counter_roots_total,moving,battles,selected,admission_ns,dense_stacks,live_entities"
    )?;
    for (index, frame) in frames.iter().enumerate() {
        let s = &frame.scale;
        writeln!(
            output,
            "{index},\"{}\",{},{},{},{},{},{},{},{}",
            s.label,
            s.zoom,
            s.roots,
            s.moving,
            s.battles,
            s.selected,
            s.admission_ns,
            s.dense_stacks,
            s.live_entities
        )?;
    }
    output.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_scale_roster_preserves_layout_and_delivers_mixed_transport() {
        use ech_sim::{BattalionType, UnitRole};

        let original = crate::personnel_ui::personnel_fixture::fixture(1_000).unwrap();
        let mixed = mixed_roster(1_000).unwrap();
        assert_eq!(mixed, mixed_roster(1_000).unwrap());
        assert_eq!(original.oob().definition(), mixed.oob().definition());
        for unit in original.units() {
            let typed = mixed.unit(unit.id()).unwrap();
            assert_eq!(unit.position(), typed.position());
            assert_eq!(unit.faction(), typed.faction());
            assert_eq!(unit.role(), typed.role());
            if unit.role() == UnitRole::Headquarters {
                assert_eq!(unit, typed);
            } else {
                assert_eq!(unit.battalion_type(), Some(BattalionType::Infantry));
            }
        }
        let mut sim = SimulationResource::new(mixed);
        move_roster_with_transport(&mut sim, true).unwrap();
        assert_eq!(sim.state().redeploying_units().count(), 480);
        let mut distribution = std::collections::BTreeMap::new();
        for unit in sim.state().units() {
            if let Some(kind) = unit.battalion_type() {
                let (count, transport, march) = distribution
                    .entry((unit.faction(), kind))
                    .or_insert((0, false, false));
                *count += 1;
                if sim.state().redeployment(unit.id()).is_some() {
                    *transport = true;
                } else if sim
                    .state()
                    .order(unit.id())
                    .is_some_and(|order| order.status().is_active())
                {
                    *march = true;
                }
            }
        }
        for side in [FactionId::SideA, FactionId::SideB] {
            for kind in BattalionType::ALL {
                let &(count, transport, march) = distribution.get(&(side, kind)).unwrap();
                assert!(transport && march);
                assert_eq!(
                    count,
                    match kind {
                        BattalionType::Infantry => 150,
                        BattalionType::MotorisedInfantry => 100,
                        _ => 50,
                    }
                );
            }
        }
        for _ in 0..64 {
            sim.advance_one_tick();
        }
        assert_eq!(sim.state().active_movement_order_ids().len(), 0);
        assert_eq!(sim.state().redeploying_units().count(), 0);
        assert_eq!(fight(&mut sim).unwrap(), 240);
        sim.state().validate_combat_indexes().unwrap();
        sim.state().validate_movement_order_index().unwrap();
    }

    #[test]
    fn scalability_script_reaches_four_unit_stacks_and_live_contact() {
        let mut sim = SimulationResource::new(
            crate::personnel_ui::personnel_fixture::fixture(1_000).unwrap(),
        );
        move_roster(&mut sim).unwrap();
        assert_eq!(sim.state().active_movement_order_ids().len(), 965);
        for _ in 0..64 {
            sim.advance_one_tick();
        }
        assert_eq!(sim.state().active_movement_order_ids().len(), 0);
        assert_eq!(fight(&mut sim).unwrap(), 240);
        assert_eq!(sim.state().combats().len(), 5);
        sim.state().validate_combat_indexes().unwrap();
        sim.state().validate_movement_order_index().unwrap();
    }
}
