//! Native frames of the retained Battalion inspector on ordinary Free Play.
//! Commands cross the production queue; selection and scrolling use client
//! adapters so this route does not claim physical mouse verification.
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_core::MicroHexCoord;
use ech_sim::{
    FactionId, FormationId, FrontLineEdge, GameCommand, HexDirection, UnitDutyExecution,
    UnitDutyRole, UnitFrontlineSlotStatus, UnitId,
};
use std::{fs, path::PathBuf, time::Instant};

use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel, apply_clock_button},
    operational_ui::{FormationSelection, InspectorState, InspectorViewport},
    overview::{Overview, ViewOverride},
    selection::MapSelection,
    session::SessionAppExt,
    simulation::{CommandQueue, SimulationResource},
};

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    started: Instant,
    stage: u32,
    frames: u32,
    selected: Option<UnitId>,
    baseline: Option<ech_sim::GameState>,
}

pub(super) fn install(app: &mut App, directory: PathBuf) {
    app.insert_resource(Probe {
        directory,
        started: Instant::now(),
        stage: 0,
        frames: 0,
        selected: None,
        baseline: None,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(Last, route);
}

fn step(world: &mut World, stage: u32) {
    let mut probe = world.resource_mut::<Probe>();
    probe.stage = stage;
    probe.frames = 0;
}

fn capture(world: &mut World, name: &str) {
    let path = world
        .resource::<Probe>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("capture image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write inspector participation evidence");
        });
}

fn route(world: &mut World) {
    assert!(
        world.resource::<Probe>().started.elapsed().as_secs() < 180,
        "inspector participation capture timed out"
    );
    world.resource_mut::<Probe>().frames += 1;
    let (stage, frames) = {
        let p = world.resource::<Probe>();
        (p.stage, p.frames)
    };
    let faction = world
        .resource::<SimulationResource>()
        .player_faction()
        .expect("launch Free Play with --faction=A or B");
    let division = FormationId::new(if faction == FactionId::SideA {
        130
    } else {
        230
    });
    match stage {
        0 => {
            assert!(world.resource::<ClockControl>().is_paused());
            fs::create_dir_all(&world.resource::<Probe>().directory).expect("capture directory");
            let first = FormationId::new(if faction == FactionId::SideA {
                110
            } else {
                210
            });
            world
                .resource_mut::<CommandQueue>()
                .push(GameCommand::CreateCorps {
                    issuing_faction: faction,
                    subordinate_formations: vec![first, division],
                });
            step(world, 10);
        }
        10 if frames > 4 => {
            let state = world.resource::<SimulationResource>().state();
            let corps = state
                .oob()
                .effective_parent(division, state.clock().elapsed())
                .unwrap()
                .id();
            let edges = (2..=7)
                .flat_map(|r| {
                    let a = MicroHexCoord::new(0, r);
                    let b = MicroHexCoord::new(1, r - 1);
                    let c = MicroHexCoord::new(1, r);
                    match faction {
                        FactionId::SideA => [
                            FrontLineEdge::new(a, b, HexDirection::NorthEast),
                            FrontLineEdge::new(a, c, HexDirection::East),
                        ],
                        FactionId::SideB => [
                            FrontLineEdge::new(b, a, HexDirection::SouthWest),
                            FrontLineEdge::new(c, a, HexDirection::West),
                        ],
                    }
                })
                .collect();
            world
                .resource_mut::<CommandQueue>()
                .push(GameCommand::CreateDefensiveFrontLineOrder {
                    issuing_faction: faction,
                    commanding_formation: corps,
                    edges,
                });
            step(world, 1);
        }
        1 if frames > 4 => {
            let state = world.resource::<SimulationResource>().state();
            let corps = state
                .oob()
                .effective_parent(division, state.clock().elapsed())
                .unwrap()
                .id();
            assert!(
                state.front_line_order_for_formation(corps).is_some(),
                "line admission"
            );
            let mut clock = world.resource_mut::<ClockControl>();
            apply_clock_button(&mut clock, ClockButtonAction::SelectSpeed(SpeedLevel::Five));
            apply_clock_button(&mut clock, ClockButtonAction::PauseToggle);
            step(world, 2);
        }
        2 if world
            .resource::<SimulationResource>()
            .clock()
            .elapsed()
            .value()
            >= 600 =>
        {
            apply_clock_button(
                &mut world.resource_mut::<ClockControl>(),
                ClockButtonAction::PauseToggle,
            );
            let state = world.resource::<SimulationResource>().state();
            let mut trace = format!(
                "Project Echelon · {faction:?} division {division}, tick {}\nProduction command queue and real simulation ticks; client selection/scroll adapters.\n",
                state.clock().elapsed().value()
            );
            let mut rear = None;
            for id in state.effective_operational_manoeuvre_battalion_ids(division) {
                let duty = state.unit_duty(id).expect("retained duty");
                let position = state.unit(id).expect("battalion").position();
                trace.push_str(&format!(
                    "{id}: ({}, {}) {duty:?}\n",
                    position.q(),
                    position.r()
                ));
                if matches!(duty.role, UnitDutyRole::Reserve | UnitDutyRole::RearSupport)
                    && duty.execution == UnitDutyExecution::AtAssignedPosition
                    && duty
                        .frontage
                        .is_some_and(|f| f.status == UnitFrontlineSlotStatus::NoSlot)
                {
                    assert_eq!(duty.destination, Some(position));
                    if faction == FactionId::SideB || id == UnitId::new(1028) {
                        rear = Some(id);
                    }
                }
            }
            let id = rear.expect("settled rear Battalion with a distinct task destination");
            let position = state.unit(id).unwrap().position();
            let center = crate::map_layout::micro_hex_center_xz(position);
            let height = crate::terrain::elevation_to_world_height(
                state.map().get(position).unwrap().elevation(),
            );
            let baseline = state.clone();
            let directory = &world.resource::<Probe>().directory;
            fs::write(directory.join("participation.txt"), trace).expect("retained observations");
            world
                .resource_mut::<MapSelection>()
                .select_unit(id, faction, false);
            world.resource_mut::<FormationSelection>().clear();
            world.resource_mut::<InspectorState>().focus_unit();
            world
                .resource_mut::<crate::toolbar::ToolbarState>()
                .activate(crate::toolbar::ToolbarContext::UnitSelection);
            world.resource_mut::<Overview>().view_override = ViewOverride::Micro;
            world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
                Some(Vec3::new(center.x, height, center.y));
            super::zoom(world, 0.9);
            {
                let mut p = world.resource_mut::<Probe>();
                p.selected = Some(id);
                p.baseline = Some(baseline);
            }
            step(world, 3);
        }
        3 if frames == 15 => {
            let id = world.resource::<Probe>().selected.unwrap();
            let state = world.resource::<SimulationResource>().state();
            let duty = state.unit_duty(id).unwrap();
            assert!(
                world
                    .query::<&Text>()
                    .iter(world)
                    .any(|text| text.contains(&duty.reason))
            );
            assert!(
                world
                    .query::<&Text>()
                    .iter(world)
                    .any(|text| text.contains("No ordinary frontage slot allocated")
                        && text.contains("No active movement route"))
            );
            capture(world, "01-current-task");
        }
        3 if frames == 30 => {
            crate::operational_ui::dossier::show_unit_operations(world);
            step(world, 5);
        }
        5 if frames == 10 => {
            let mut query = world.query_filtered::<&mut ScrollPosition, With<InspectorViewport>>();
            query.single_mut(world).expect("inspector viewport").y = 403.;
            step(world, 4);
        }
        4 if frames == 15 => {
            assert_eq!(
                crate::operational_ui::dossier::visible_page(world),
                Some(crate::operational_ui::dossier::Page::Operations)
            );
            capture(world, "02-frontage-execution");
        }
        4 if frames > 30 => {
            let probe = world.resource::<Probe>();
            if ["01-current-task.ppm", "02-frontage-execution.ppm"]
                .into_iter()
                .all(|file| probe.directory.join(file).is_file())
            {
                assert_eq!(
                    world.resource::<SimulationResource>().state(),
                    probe.baseline.as_ref().unwrap()
                );
                eprintln!(
                    "Project Echelon native inspector participation PASS {faction:?} division {division}"
                );
                world.write_message(AppExit::Success);
            }
        }
        _ => {}
    }
}
