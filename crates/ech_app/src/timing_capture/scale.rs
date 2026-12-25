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

pub(super) fn artillery_enabled() -> bool {
    std::env::var("ECH_SCALE_ARTILLERY").as_deref() == Ok("1")
}

pub(super) fn support_enabled() -> bool {
    std::env::var("ECH_SCALE_SUPPORT").as_deref() == Ok("1")
}

/// Keep the original commands, movement mix and stack density. Alternate
/// the defender's first rear cell between an AT unit and an engineer so
/// both effects are exercised alongside artillery in the same camera sweep.
pub(super) fn support_roster(count: usize) -> Result<ech_sim::GameState, String> {
    use ech_sim::{BattalionType::*, MovementProfile};
    crate::personnel_ui::personnel_fixture::fixture_with_profiles(count, |division, offset| {
        let column = division / 2 % 10;
        let row = division / 20;
        let light = (column.div_ceil(2) + row).is_multiple_of(2);
        let at = if light { LightAntiTank } else { HeavyAntiTank };
        let (rear, other) = if row.is_multiple_of(2) {
            (at, CombatEngineer)
        } else {
            (CombatEngineer, at)
        };
        let kind = match offset {
            0 => LightArmour,
            1 => rear,
            2 => match (column.div_ceil(2) + division % 2 + row) % 4 {
                0 => LightArtillery,
                1 => MediumArtillery,
                2 => HeavyArtillery,
                _ => SuperHeavyArtillery,
            },
            3 => other,
            4 if light => LightAntiAir,
            4 => HeavyAntiAir,
            5 => Infantry,
            6 => MotorisedInfantry,
            7 => CavalryRecon,
            _ => ArmouredCarRecon,
        };
        MovementProfile::Specialised(kind)
    })
}

pub(super) fn support_metadata(state: &ech_sim::GameState) -> String {
    let mut classes = std::collections::BTreeMap::new();
    let (mut at, mut eng, mut aa) = (0u64, 0u64, 0u64);
    for u in state.units() {
        if let Some(kind) = u.battalion_type()
            && let Some(spec) = kind.support()
            && let Some(s) = state.support_status(u.id())
        {
            *classes.entry(kind).or_insert(0usize) += 1;
            if spec.anti_tank > 0 {
                at += s.duties;
            } else if spec.engineering > 0 {
                eng += s.duties;
            } else {
                aa += s.duties;
            }
        }
    }
    format!(
        "ECH_SCALE_SUPPORT=1\nspecialists={classes:?}\nanti_tank_duties={at}\nengineer_duties={eng}\nair_duties={aa}\n"
    )
}

/// One gun Battalion, eight mixed manoeuvre leaves and the original HQ per
/// Division. The second column stays behind the lead on both sides. At every
/// row's q=1 fight, Side A's heavy and Side B's light guns are both in range.
pub(super) fn artillery_roster(count: usize) -> Result<ech_sim::GameState, String> {
    use ech_sim::{BattalionType::*, MovementProfile};
    crate::personnel_ui::personnel_fixture::fixture_with_profiles(count, |division, offset| {
        let column = division / 2 % 10;
        let kind = if offset == 1 {
            // Alternate strategic and ordinary movement within each pair
            // of neighbouring Divisions. Each row has five of each class.
            let side_shift = if division.is_multiple_of(2) { 2 } else { 0 };
            match (column.div_ceil(2) + side_shift) % 4 {
                0 => LightArtillery,
                1 => MediumArtillery,
                2 => HeavyArtillery,
                _ => SuperHeavyArtillery,
            }
        } else {
            let slot = offset.saturating_sub(1);
            match (slot as usize + division) % 8 {
                0 | 4 => Infantry,
                1 | 5 => MotorisedInfantry,
                2 => CavalryRecon,
                3 => MotorisedRecon,
                6 => ArmouredCarRecon,
                _ => LightArmour,
            }
        };
        MovementProfile::Specialised(kind)
    })
}

/// Read the actual starting and ending roster outside measured frames.
/// Frame observations use only the simulation's cumulative work counters.
pub(super) fn artillery_metadata(state: &ech_sim::GameState) -> String {
    let mut classes = std::collections::BTreeMap::new();
    let (mut guns, mut ammo, mut pulses) = (0u64, 0u64, 0u64);
    for unit in state.units() {
        if let Some(kind) = unit.battalion_type()
            && kind.artillery().is_some()
            && let Some(status) = state.artillery_status(unit.id())
        {
            *classes.entry(kind).or_insert(0usize) += 1;
            guns += u64::from(status.operational_guns);
            ammo += u64::from(status.ammunition);
            pulses += status.pulses;
        }
    }
    let total = classes.values().sum::<usize>();
    format!(
        "artillery_class_counts={classes:?}\nartillery_battalions={total}\noperational_guns={guns}\nartillery_ammunition={ammo}\nartillery_pulses={pulses}\nartillery_work={:?}\n",
        state.artillery_work()
    )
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
    artillery: ech_sim::ArtilleryWork,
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
    frame.scale.artillery = state.artillery_work();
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
        "frame,view,zoom,counter_roots_total,moving,battles,selected,admission_ns,dense_stacks,live_entities,artillery_queries_total,artillery_candidates_total,artillery_contributions_total,artillery_range_rebuilds_total"
    )?;
    for (index, frame) in frames.iter().enumerate() {
        let s = &frame.scale;
        writeln!(
            output,
            "{index},\"{}\",{},{},{},{},{},{},{},{},{},{},{},{}",
            s.label,
            s.zoom,
            s.roots,
            s.moving,
            s.battles,
            s.selected,
            s.admission_ns,
            s.dense_stacks,
            s.live_entities,
            s.artillery.queries,
            s.artillery.candidates,
            s.artillery.contributions,
            s.artillery.range_rebuilds,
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
            for kind in BattalionType::MANOEUVRE {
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
    fn combat_support_scale_exercises_both_factions_and_live_defences() {
        let state = support_roster(1_000).unwrap();
        let mut sim = SimulationResource::new(state);
        move_roster_with_transport(&mut sim, true).unwrap();
        let mut movement = std::collections::BTreeSet::new();
        for u in sim.state().units() {
            if let Some(kind) = u.battalion_type()
                && kind.support().is_some()
                && u.position().q().abs() > 4
            {
                movement.insert((
                    u.faction(),
                    kind,
                    sim.state().redeployment(u.id()).is_some(),
                ));
            }
        }
        assert_eq!(movement.len(), 2 * 5 * 2);
        assert_eq!(sim.state().redeploying_units().count(), 480);
        for _ in 0..64 {
            sim.advance_one_tick();
        }
        assert_eq!(sim.state().active_movement_order_ids().len(), 0);
        assert_eq!(fight(&mut sim).unwrap(), 240);
        for _ in 0..8 {
            sim.advance_one_tick();
        }
        let metadata = support_metadata(sim.state());
        assert!(!metadata.contains("anti_tank_duties=0"), "{metadata}");
        assert!(!metadata.contains("engineer_duties=0"), "{metadata}");
        assert!(metadata.contains("air_duties=0"));
        assert!(sim.state().artillery_work().contributions > 0);
        sim.state().validate_combat_indexes().unwrap();
    }

    #[test]
    fn artillery_scale_delivers_all_classes_to_dense_stacks_and_supports_both_sides() {
        let state = artillery_roster(1_000).unwrap();
        let metadata = artillery_metadata(&state);
        assert!(metadata.contains("artillery_battalions=100\n"));
        assert!(metadata.contains("operational_guns=1200\n"));
        for kind in ech_sim::BattalionType::ALL {
            if kind.artillery().is_some() {
                assert!(metadata.contains(&format!("{kind:?}: 25")));
            }
        }
        let mut sim = SimulationResource::new(state);
        move_roster_with_transport(&mut sim, true).unwrap();
        assert_eq!(sim.state().redeploying_units().count(), 480);
        let mut moving = std::collections::BTreeSet::new();
        for unit in sim.state().units() {
            if let Some(kind) = unit.battalion_type()
                && kind.artillery().is_some()
                && unit.position().q().abs() > 4
            {
                moving.insert((
                    unit.faction(),
                    kind,
                    sim.state().redeployment(unit.id()).is_some(),
                ));
            }
        }
        assert_eq!(moving.len(), 2 * 4 * 2);
        for _ in 0..64 {
            sim.advance_one_tick();
        }
        assert_eq!(sim.state().active_movement_order_ids().len(), 0);
        assert_eq!(sim.state().redeploying_units().count(), 0);
        assert_eq!(fight(&mut sim).unwrap(), 240);
        assert_eq!(sim.state().combats().len(), 5);
        for _ in 0..64 {
            sim.advance_one_tick();
        }
        assert!(sim.state().artillery_work().contributions >= 10);
        for row in 0..5 {
            for column in [2, 12] {
                let gun = UnitId::new(row * 200 + column);
                assert!(sim.state().artillery_status(gun).unwrap().pulses > 0);
            }
        }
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
