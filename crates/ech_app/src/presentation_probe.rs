//! Opt-in wheel reproduction through native Bevy input and rendered hit geometry.
use crate::{
    overview::{Overview, ViewOverride},
    selection::MapSelection,
    session::SessionAppExt,
    simulation::SimulationResource,
    units::micro_stacks::MicroCounterRegions,
};
use bevy::{
    input::mouse::{MouseScrollUnit, MouseWheel},
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::UnitId;
use std::path::PathBuf;

pub(crate) struct ZoomProbe;
#[derive(Resource)]
struct Trial {                                                                                                                                                                                                                              
    path: PathBuf,
    frame: u32,
    snapshot: Option<ech_sim::GameState>,
    levels: Vec<&'static str>,
    scale_on_face: f32,
    scale_on_hud: f32,
    capture_at: u32,
}

impl Plugin for ZoomProbe {
    fn build(&self, app: &mut App) {
        if let Some(path) = std::env::var_os("ECH_ZOOM_WATCH").map(PathBuf::from) {
            std::fs::create_dir_all(&path).expect("native wheel output");
            app.insert_resource(Witness { path, ..default() })
                .add_session_systems(Last, observe_native);
            return;
        }
        let Some(path) = std::env::var_os("ECH_ZOOM_CAPTURE").map(PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&path).expect("zoom trial directory");
        app.insert_resource(Trial {
            path,
            frame: 0,
            snapshot: None,
            levels: vec![],
            scale_on_face: 0.,
            scale_on_hud: 0.,
            capture_at: u32::MAX,
        })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_session_systems(First, wheel)
        .add_session_systems(
            PreUpdate,
            point
                .after(bevy::input::InputSystems)
                .before(bevy::ui::UiSystems::Focus)
                .before(crate::ui_theme::route_ui_input),
        )
        .add_session_systems(Last, check);
    }
}

/// Read-only observer for physical Windows input, separate from scripted runs.
/// No camera, pointer, selection or clock setup is performed in this mode.
#[derive(Resource, Default)]
struct Witness {
    path: PathBuf,
    start: Option<ech_sim::GameState>,
    level: Option<&'static str>,
    pointer_down: Option<Vec2>,
    wheel_in: bool,
    wheel_out: bool,
    single: bool,
    dragged: bool,
    pending: Option<(&'static str, u8)>,
    captures: usize,
}

#[allow(clippy::too_many_arguments)]
fn observe_native(
    raw: Res<crate::selection::RapidClick>,
    mut witness: ResMut<Witness>,
    overview: Res<Overview>,
    selection: Res<MapSelection>,
    simulation: Res<SimulationResource>,
    scroll: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    mouse: Res<ButtonInput<MouseButton>>,
    window: Single<&Window>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let level = overview.label();
    let point = window.cursor_position();
    if witness.start.is_none() {
        witness.start = Some(simulation.state().clone());
    }
    if witness.level != Some(level) || scroll.delta.y != 0. {
        eprintln!(
            "Project Echelon Windows wheel={} cursor={point:?} level={level} selection={:?}",
            scroll.delta.y,
            selection.units()
        );
        witness.wheel_in |= scroll.delta.y > 0.;
        witness.wheel_out |= scroll.delta.y < 0.;
        witness.level = Some(level);
        witness.pending = Some((level, 6));
    }
    if mouse.just_pressed(MouseButton::Left) {
        witness.pointer_down = raw.drag_origin.or(point);
        eprintln!(
            "Project Echelon Windows press raw_drag={:?} sampled={point:?}",
            raw.drag_origin
        );
    }
    if mouse.just_released(MouseButton::Left) {
        let origin = witness.pointer_down.take();
        eprintln!(
            "Project Echelon Windows release from={origin:?} to={point:?} boxes={} selection={:?}",
            selection.box_revision(),
            selection.units()
        );
        let drag = origin.zip(point).is_some_and(|(a, b)| a.distance(b) > 12.);
        if drag && selection.box_revision() > 0 && selection.units().iter().count() > 1 {
            witness.dragged = true;
            witness.pending = Some(("rectangle", 6));
        } else if !drag && selection.single_selected_unit().is_some() {
            witness.single = true;
            witness.pending = Some(("click", 6));
        }
    }
    if let Some((label, frames)) = witness.pending {
        if frames > 0 {
            witness.pending = Some((label, frames - 1));
        } else {
            let file = witness
                .path
                .join(format!("{:02}-{label}.ppm", witness.captures));
            commands.spawn(Screenshot::primary_window()).observe(
                move |event: On<ScreenshotCaptured>| {
                    write_frame(&event, &file);
                },
            );
            witness.captures += 1;
            witness.pending = None;
        }
    } else if witness.dragged
        && witness.single
        && witness.wheel_in
        && witness.wheel_out
        && overview.tier() == crate::overview::ZoomTier::Regional
    {
        assert!(witness.start.as_ref() == Some(simulation.state()));
        eprintln!(
            "Project Echelon native wheel, click and rectangle passed. Simulation unchanged."
        );
        exit.write(AppExit::Success);
    }
}

fn scale(world: &mut World) -> f32 {
    let Projection::Orthographic(p) = world
        .query_filtered::<&Projection, With<Camera3d>>()
        .single(world)
        .unwrap()
    else {
        panic!("orthographic camera")
    };
    p.scale
}

fn hq(world: &World) -> UnitId {
    let faction = world
        .resource::<SimulationResource>()
        .player_faction()
        .unwrap();
    UnitId::new(if faction == ech_sim::FactionId::SideA {
        1090
    } else {
        2090
    })
}

fn wheel(world: &mut World) {
    let frame = world.resource::<Trial>().frame;
    if frame == 0 {
        let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
        window.resolution.set_scale_factor_override(Some(1.));
        window.resolution.set(1920., 1080.);
    }
    if frame == 35 {
        let sim = world.resource::<SimulationResource>().state();
        let pos = sim.unit(hq(world)).unwrap().position();
        let point = crate::offensive::world_cell(sim, pos).unwrap();
        let snapshot = sim.clone();
        world.resource_mut::<Trial>().snapshot = Some(snapshot);
        world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(point);
    }
    let y = match frame {
        50..=66 | 200..=260 if frame.is_multiple_of(2) => 1.,
        90 | 104 | 120..=192 if frame.is_multiple_of(4) || frame == 90 => -1.,
        _ => return,
    };
    let window = world
        .query_filtered::<Entity, With<Window>>()
        .single(world)
        .unwrap();
    world.write_message(MouseWheel {
        phase: bevy::input::touch::TouchPhase::Moved,
        unit: MouseScrollUnit::Line,
        x: 0.,
        y,
        window,
    });
}

fn point(world: &mut World) {
    let frame = world.resource::<Trial>().frame;
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    let ui = world.resource::<UiScale>().0;
    let cursor = match frame {
        70..=93 => {
            let id = hq(world);
            let p = world
                .resource::<MicroCounterRegions>()
                .visible_units()
                .find(|(unit, _)| *unit == id)
                .expect("visible HQ")
                .1
                .center();
            if matches!(frame, 75 | 76) {
                let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
                mouse.press(MouseButton::Left);
                if frame == 76 {
                    mouse.clear();
                    mouse.release(MouseButton::Left);
                }
            }
            p * ui
        }
        100..=106 => Vec2::new(35., 20.),
        258..=289 => world
            .query::<(
                &crate::session::Action,
                &UiGlobalTransform,
                &InheritedVisibility,
            )>()
            .iter(world)
            .find_map(|(a, position, visible)| {
                (*a == crate::session::Action::Overview && visible.get())
                    .then_some(position.affine().translation)
            })
            .expect("view switch"),
        _ => Vec2::new(792., 411.),
    };
    let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
    window.bypass_change_detection().focused = true;
    window
        .bypass_change_detection()
        .set_cursor_position(Some(cursor));
}

fn snap(world: &mut World, label: &str) {
    let trial = world.resource::<Trial>();
    let file = trial.path.join(format!("{:03}-{label}.ppm", trial.frame));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |e: On<ScreenshotCaptured>| write_frame(&e, &file));
}

fn write_frame(e: &ScreenshotCaptured, file: &std::path::Path) {
    let image = e.image.clone().try_into_dynamic().unwrap().to_rgb8();
    let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
    bytes.extend_from_slice(image.as_raw());
    std::fs::write(file, bytes).unwrap();
}

fn check(world: &mut World) {
    let frame = world.resource::<Trial>().frame;
    let view = world.resource::<Overview>();
    let label = view.label();
    assert_eq!(view.view_override, ViewOverride::Auto);
    let size = scale(world);
    if frame >= 70
        && (world.resource::<Trial>().levels.last().copied() != Some(label)
            || matches!(frame, 89 | 91 | 103 | 105 | 192 | 255))
    {
        let selection = world.resource::<MapSelection>().single_selected_unit();
        let blocked = world
            .resource::<crate::ui_theme::UiInputCapture>()
            .blocks_map_pointer();
        eprintln!(
            "Project Echelon wheel frame={frame} scale={size} label={label} selected={selection:?} pointer_blocked={blocked}"
        );
        if world.resource::<Trial>().levels.last().copied() != Some(label) {
            world.resource_mut::<Trial>().levels.push(label);
            world.resource_mut::<Trial>().capture_at = frame + 3;
        }
        if frame == 89 {
            world.resource_mut::<Trial>().scale_on_face = size;
            snap(world, "physical");
        }
        if frame == 91 {
            assert!(
                size > world.resource::<Trial>().scale_on_face,
                "wheel blocked over the selected HQ"
            );
            eprintln!(
                "Project Echelon wheel over HQ changed={}",
                size > world.resource::<Trial>().scale_on_face
            );
        }
        if frame == 103 {
            world.resource_mut::<Trial>().scale_on_hud = size;
        }
        if frame == 105 {
            assert_eq!(
                size,
                world.resource::<Trial>().scale_on_hud,
                "wheel leaked through HUD"
            );
        }
    }
    if frame == world.resource::<Trial>().capture_at {
        snap(world, label);
    }
    if frame == 288 {
        snap(world, "overview-help");
    }
    if frame == 302 {
        let trial = world.resource::<Trial>();
        assert_eq!(
            trial.levels,
            [
                "Auto - Tactical",
                "Auto - Regiment",
                "Auto - Division",
                "Auto - Corps",
                "Auto - Regional",
                "Auto - Corps",
                "Auto - Division",
                "Auto - Regiment",
                "Auto - Tactical"
            ]
        );
        assert!(trial.snapshot.as_ref() == Some(world.resource::<SimulationResource>().state()));
        assert_eq!(
            world.resource::<MapSelection>().single_selected_unit(),
            Some(hq(world))
        );
        eprintln!(
            "Project Echelon wheel levels={:?} authority and selection preserved",
            trial.levels
        );
        world.write_message(AppExit::Success);
    }
    world.resource_mut::<Trial>().frame += 1;
}
