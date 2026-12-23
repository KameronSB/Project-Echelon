//! Native renderer evidence through the production pointer, selection and queue paths.
use std::{fs, path::PathBuf, time::Instant};

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::{
    FactionId, FormationId, FormationMarchReview, GameState, RelocationPlanId, RelocationRequest,
    RelocationStatus, TerritorialControl, UnitId,
};

use super::{button_point, focus, map_point};
use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel},
    operational_ui::FormationSelection,
    relocation::{RelocationAction, RelocationUi},
    selection::MapSelection,
    session::SessionAppExt,
    simulation::{CommandQueue, SimulationResource},
    toolbar::ToolbarAction,
    units::micro_stacks::MicroCounterDiagnostics,
};

const FORMATION: FormationId = FormationId::new(110);
const INSPECT_SOURCE: u8 = 37;
const INSPECT_PARENT: u8 = 38;

#[cfg(debug_assertions)]
#[path = "stability.rs"]
mod stability;

#[cfg(debug_assertions)]
#[path = "authority.rs"]
mod authority;

#[derive(Resource)]
struct MarchCapture {
    directory: PathBuf,
    start: Instant,
    step: u8,
    frame: u32,
    phase: u32,
    pressed_at: Option<Vec2>,
    headquarters: Option<UnitId>,
    before: Option<GameState>,
    expected: Option<FormationMarchReview>,
    plan: Option<RelocationPlanId>,
    trace: String,
    direct_opening: Option<FormationId>,
    command_ux: bool,
}

pub(in crate::counter_ui_probe) fn install_march(app: &mut App, directory: PathBuf) {
    #[cfg(debug_assertions)]
    if let Ok(mode) = std::env::var("ECH_AUTHORITY_GATE") {
        return authority::install(app, directory, &mode);
    }
    #[cfg(debug_assertions)]
    if let Ok(route) = std::env::var("ECH_STABILITY_ROUTE") {
        return stability::install(app, directory, &route);
    }
    app.insert_resource(MarchCapture {
        directory,
        start: Instant::now(),
        step: 0,
        frame: 0,
        phase: 0,
        pressed_at: None,
        headquarters: None,
        before: None,
        expected: None,
        plan: None,
        trace: "stage,tick,hq_q,hq_r,plan_status\n".into(),
        direct_opening: None,
        command_ux: std::env::var_os("ECH_COMMAND_UX_CAPTURE").is_some(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, prepare)
    .add_session_systems(Last, advance)
    .add_systems(
        PreUpdate,
        pointer
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
}

fn resize(world: &mut World, width: f32, height: f32, scale: f32) {
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set_scale_factor_override(Some(1.));
        window.resolution.set(width, height);
    }
    world
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale = scale;
}

fn prepare(world: &mut World) {
    world.resource_mut::<MarchCapture>().frame += 1;
    if world.resource::<MarchCapture>().frame != 1 {
        return;
    }
    let directory = world.resource::<MarchCapture>().directory.clone();
    fs::create_dir_all(directory).expect("formation march capture directory");
    assert!(world.resource::<ClockControl>().is_paused());
    if let Ok(opening) = std::env::var("ECH_FRONTAGE_REVIEW") {
        use crate::overview::{Overview, ViewOverride};
        let view = match opening.as_str() {
            "march-direct" | "march-army-move" => ViewOverride::Auto,
            "march-join" | "march-advance" | "march-release" => ViewOverride::Micro,
            "march-regiment" => ViewOverride::Macro,
            "march-organic" => ViewOverride::Formations,
            "march-brigade" => ViewOverride::Micro,
            _ => panic!("choose a direct movement opening for this pointer route"),
        };
        let formation = world
            .resource::<FormationSelection>()
            .selected()
            .expect("whole command");
        world.resource_mut::<Overview>().view_override = view;
        let mut capture = world.resource_mut::<MarchCapture>();
        capture.direct_opening = Some(formation);
        capture.step = match opening.as_str() {
            "march-direct" if std::env::var_os("ECH_ADVANCE_ROUTE").is_some() => 28,
            "march-join" => 20,
            "march-release" => 26,
            "march-advance" => 27,
            _ => 13,
        };
        resize(world, 1920., 1080., 1.);
        if world.resource::<MarchCapture>().step == 13 {
            choose_direct_destination(world, false);
        } else if opening == "march-join" {
            focus(world, ech_core::MicroHexCoord::new(0, 0));
        } else if world.resource::<MarchCapture>().step == 28 {
            world.resource_mut::<Overview>().force_micro();
            focus(world, ech_core::MicroHexCoord::new(1, 2));
        }
        return;
    }
    let state = world.resource::<SimulationResource>().state();
    let headquarters = state
        .oob()
        .formation(FORMATION)
        .and_then(ech_sim::FormationRecord::hq_unit)
        .expect("Free Play Division 110 has its own HQ");
    let origin = state
        .unit(headquarters)
        .expect("physical Division HQ")
        .position();
    let mut candidates = state
        .map()
        .iter()
        .filter(|tile| {
            tile.is_traversable()
                && (3..=5).contains(&origin.distance_to(tile.coordinate()))
                && state.control_at(tile.coordinate())
                    == Some(TerritorialControl::Controlled(FactionId::SideA))
                && state.occupants_at(tile.coordinate()).is_empty()
        })
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    candidates.sort_by_key(|cell| (origin.distance_to(*cell), *cell));
    let expected = candidates
        .into_iter()
        .take(64)
        .find_map(|hq_destination| {
            let review = state
                .preview_player_march(
                    RelocationRequest {
                        issuing_faction: FactionId::SideA,
                        formation: FORMATION,
                        hq_destination,
                        facing: state
                            .automatic_march_facing(
                                FORMATION,
                                FactionId::SideA,
                                hq_destination,
                                false,
                            )
                            .ok()?,
                    },
                    false,
                )
                .ok()?
                .march;
            review.excluded.is_empty().then_some(review)
        })
        .expect("bounded read-only probe setup finds an intact friendly destination");
    let baseline = state.clone();
    let mut capture = world.resource_mut::<MarchCapture>();
    capture.headquarters = Some(headquarters);
    capture.before = Some(baseline);
    capture.expected = Some(expected);
    if capture.command_ux {
        capture.step = 30;
    }
    resize(world, 1920., 1080., 1.);
    world
        .resource_mut::<crate::overview::Overview>()
        .force_micro();
    world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = 0.60;
        }
    }
    focus(world, origin);
}

fn click_position(world: &mut World, step: u8) -> Option<Vec2> {
    match step {
        0 | 1 => {
            let headquarters = world.resource::<MarchCapture>().headquarters;
            world
                .resource::<MicroCounterDiagnostics>()
                .counters
                .iter()
                .find(|counter| counter.headquarters == headquarters)
                .map(|counter| counter.rect.center())
        }
        2 | 16 => button_point(world, ToolbarAction::Relocate),
        3 => button_point(world, RelocationAction::Begin),
        4 | 13..=15 => {
            let destination = world
                .resource::<MarchCapture>()
                .expected
                .as_ref()?
                .preview
                .request
                .hq_destination;
            map_point(world, destination)
        }
        6 | 26 | 27 => button_point(world, RelocationAction::Confirm),
        20 | 24 => crate::frontline::probe_assignment_point(world),
        28 => map_point(world, ech_core::MicroHexCoord::new(1, 2)),
        21 | 23 | 31 | 32 | 35 | INSPECT_SOURCE | INSPECT_PARENT => {
            let entity = match step {
                31 => crate::command_cards::card_entity(world, FORMATION)?,
                32 | 35 => crate::hud_probe::rendered_button(world, "Keys F1")?,
                INSPECT_SOURCE => crate::hud_probe::rendered_button(world, "Inspect")?,
                INSPECT_PARENT => crate::hud_probe::rendered_button(world, "Go to parent")?,
                _ => crate::hud_probe::rendered_button(world, "Confirm")?,
            };
            let ratio = world.query::<&Window>().single(world).ok()?.scale_factor()
                * world.resource::<UiScale>().0;
            Some(world.get::<UiGlobalTransform>(entity)?.affine().translation / ratio)
        }
        7 => button_point(world, ClockButtonAction::SelectSpeed(SpeedLevel::Five)),
        8 | 10 => button_point(world, ClockButtonAction::PauseToggle),
        11 => button_point(world, RelocationAction::CancelPlan),
        _ => None,
    }
}

fn pointer(world: &mut World) {
    let capture = world.resource::<MarchCapture>();
    let (step, phase, frame) = (capture.step, capture.phase, capture.frame);
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    let press = phase == 5 || step == 1 && phase == 8;
    let release = phase == 6 || step == 1 && phase == 9;
    if frame >= 70 && press && matches!(step, 22 | 33 | 36) {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(match step {
                33 => KeyCode::F1,
                36 => KeyCode::Escape,
                _ => KeyCode::KeyV,
            });
    }
    let point = if frame >= 70
        && matches!(step, 0..=4 | 6..=8 | 10 | 11 | 13..=16 | 20 | 21 | 23 | 24 | 26..=28 | 31 | 32 | 35 | INSPECT_SOURCE | INSPECT_PARENT)
    {
        if press {
            let point = click_position(world, step);
            assert!(
                point.is_some(),
                "stage {step} pointer target must be rendered"
            );
            world.resource_mut::<MarchCapture>().pressed_at = point;
            point
        } else if release {
            world.resource_mut::<MarchCapture>().pressed_at.take()
        } else {
            None
        }
    } else {
        None
    };
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        if (point.is_some() || matches!(step, 22 | 33 | 36) && press) && !window.focused {
            eprintln!("Project Echelon probe supplies window focus for the pointer gesture");
            window.bypass_change_detection().focused = true;
        }
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|point| point * scale));
    }
    if point.is_some() && (press || release) {
        if step == 20 {
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
        }
        if step == 14 {
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ShiftLeft);
        }
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        let button = if matches!(step, 4 | 13..=15 | 20 | 28) {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        mouse.press(button);
        if release {
            mouse.clear();
            mouse.release(button);
        }
    }
    if frame >= 70 && step == 0 && phase == 29 {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
    }
}

fn screenshot(world: &mut World, name: &str) {
    let capture = world.resource::<MarchCapture>();
    let expected =
        if capture.step < 5 || (30..34).contains(&capture.step) || capture.direct_opening.is_some()
        {
            (1920, 1080)
        } else {
            (1280, 720)
        };
    let path = world
        .resource::<MarchCapture>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("march screenshot")
                .to_rgb8();
            assert_eq!(image.dimensions(), expected);
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write march screenshot");
        });
}

fn observation(world: &mut World, label: &str) {
    let state = world.resource::<SimulationResource>().state();
    let capture = world.resource::<MarchCapture>();
    let hq = state
        .unit(capture.headquarters.expect("HQ for March capture"))
        .expect("physical HQ");
    let plan = state
        .formation_relocation(FORMATION)
        .map(|plan| plan.status);
    let row = format!(
        "{label},{},{},{},{plan:?}\n",
        state.clock().elapsed().value(),
        hq.position().q(),
        hq.position().r()
    );
    world.resource_mut::<MarchCapture>().trace.push_str(&row);
}

fn assert_preview(world: &World) {
    let capture = world.resource::<MarchCapture>();
    let ui = world.resource::<RelocationUi>();
    assert_eq!(ui.march.as_ref(), capture.expected.as_ref());
    assert_eq!(
        Some(world.resource::<SimulationResource>().state()),
        capture.before.as_ref()
    );
    assert!(world.resource::<CommandQueue>().is_empty());
}

fn choose_direct_destination(world: &mut World, append: bool) {
    let capture = world.resource::<MarchCapture>();
    let formation = capture.direct_opening.unwrap_or(FORMATION);
    let state = world.resource::<SimulationResource>().state();
    let anchor = state
        .oob()
        .formation(formation)
        .unwrap()
        .hq_unit()
        .or_else(|| {
            state
                .effective_operational_manoeuvre_battalion_ids(formation)
                .first()
                .copied()
        })
        .expect("physical focus member");
    let origin = state.unit(anchor).unwrap().position();
    let current = state
        .formation_relocation(formation)
        .map(|plan| plan.preview.request.hq_destination);
    let mut candidates = state
        .map()
        .iter()
        .filter(|tile| {
            tile.is_traversable()
                && (3..=5).contains(&origin.distance_to(tile.coordinate()))
                && Some(tile.coordinate()) != current
                && state.control_at(tile.coordinate())
                    == Some(TerritorialControl::Controlled(FactionId::SideA))
                && state.occupants_at(tile.coordinate()).is_empty()
        })
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    candidates.sort_by_key(|cell| (origin.distance_to(*cell), *cell));
    let review = candidates
        .into_iter()
        .take(64)
        .find_map(|hq_destination| {
            let request = RelocationRequest {
                issuing_faction: FactionId::SideA,
                formation,
                hq_destination,
                facing: crate::relocation::direct_facing(state, formation, hq_destination, append),
            };
            let proposal = state.preview_player_march(request, append).ok()?;
            if proposal.requires_review() {
                return None;
            }
            let review = proposal.march;
            review.excluded.is_empty().then_some(review)
        })
        .expect("native direct route finds an intact assembly proposal");
    let target = review.preview.request.hq_destination;
    let before = state.clone();
    let mut capture = world.resource_mut::<MarchCapture>();
    capture.expected = Some(review);
    capture.before = Some(before);
    focus(world, target);
}

fn check_stage(world: &mut World, step: u8) {
    let capture = world.resource::<MarchCapture>();
    if (30..=36).contains(&step) {
        use crate::hud::{HudLayout, HudPanel};
        assert_eq!(
            Some(world.resource::<SimulationResource>().state()),
            capture.before.as_ref()
        );
        assert!(world.resource::<CommandQueue>().is_empty());
        if step > 30 {
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(FORMATION)
            );
        }
        assert_eq!(
            world.resource::<HudLayout>().visible(HudPanel::Reference),
            matches!(step, 32 | 35)
        );
        match step {
            30 => screenshot(world, "opening-shelf"),
            31 => screenshot(world, "selected-card"),
            32 => screenshot(world, "controls"),
            34 => screenshot(world, "compact-command"),
            35 => screenshot(world, "compact-controls"),
            _ => {}
        }
        return;
    }
    if step >= 20 {
        let formation = capture.direct_opening.unwrap();
        let state = world.resource::<SimulationResource>().state();
        assert_eq!(state.clock().elapsed().value(), 0);
        let parent = state
            .oob()
            .effective_parent(formation, state.clock().elapsed());
        let image = match step {
            20 => {
                assert!(parent.is_none());
                assert!(crate::hud_probe::rendered_button(world, "Confirm").is_some());
                "12-combined-review"
            }
            21 => {
                assert_eq!(parent.unwrap().kind(), ech_sim::FormationKind::ArmyCorps);
                assert!(state.can_amend_operation(formation, false));
                "13-joined"
            }
            22 => {
                assert!(state.can_amend_operation(formation, false));
                assert!(crate::hud_probe::rendered_button(world, "Confirm").is_some());
                "14-leave-review"
            }
            23 => {
                assert_eq!(parent.unwrap().kind(), ech_sim::FormationKind::ArmyCorps);
                assert!(!state.can_amend_operation(formation, false));
                "15-left-still-reports"
            }
            INSPECT_SOURCE | INSPECT_PARENT => {
                let expected = if step == INSPECT_SOURCE {
                    formation
                } else {
                    parent.unwrap().id()
                };
                assert_eq!(
                    world.resource::<FormationSelection>().selected(),
                    Some(expected)
                );
                assert!(world.resource::<CommandQueue>().is_empty());
                assert_eq!(Some(state), capture.before.as_ref());
                if step == INSPECT_SOURCE {
                    "inspect-child"
                } else {
                    "inspect-parent"
                }
            }
            24 | 25 => {
                let tool = world.resource::<crate::frontline::FrontLineToolState>();
                let order = tool
                    .selected_order()
                    .expect("click selects a visible order");
                let line = state
                    .front_line_order(order)
                    .expect("selected order exists");
                assert_eq!(
                    world.resource::<FormationSelection>().selected(),
                    Some(line.commanding_formation())
                );
                if let Some(topology) = state.last_committed_frontage_presentation(order) {
                    let selected = tool
                        .selected_component()
                        .expect("click selects a committed component");
                    assert!(topology.component(selected).is_some());
                }
                assert!(world.resource::<CommandQueue>().is_empty());
                if step == 24 {
                    "selected-line"
                } else {
                    "selected-macro"
                }
            }
            26 => {
                let plan = state.formation_relocation(formation).unwrap();
                assert_eq!(plan.preview.participants.len(), 10);
                "16-release-ordered"
            }
            27 | 28 => {
                let line = state.front_line_order_for_formation(formation).unwrap();
                assert_eq!(
                    state
                        .objective_for_source(line.id())
                        .unwrap()
                        .objective
                        .target,
                    ech_core::MicroHexCoord::new(1, 2)
                );
                assert!(
                    state
                        .objective_for_source(line.id())
                        .unwrap()
                        .offensive_plan
                        .is_some()
                );
                "17-capture-ordered"
            }
            _ => unreachable!(),
        };
        screenshot(world, image);
        return;
    }
    match step {
        0 => {
            assert!(world.resource::<FormationSelection>().is_empty());
            assert_eq!(
                world.resource::<MapSelection>().single_selected_unit(),
                capture.headquarters
            );
            assert_eq!(
                Some(world.resource::<SimulationResource>().state()),
                capture.before.as_ref()
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            screenshot(world, "01-physical-hq-single-click");
        }
        1 => {
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(FORMATION)
            );
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert_eq!(
                Some(world.resource::<SimulationResource>().state()),
                capture.before.as_ref()
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            screenshot(world, "02-division-double-click");
        }
        3 => {
            assert!(world.resource::<RelocationUi>().drafting);
            let target = capture
                .expected
                .as_ref()
                .unwrap()
                .preview
                .request
                .hq_destination;
            focus(world, target);
        }
        4 => {
            assert_preview(world);
            screenshot(world, "03-wide-march-review");
        }
        5 => {
            assert_preview(world);
            screenshot(world, "04-compact-march-review");
        }
        6 => {
            let state = world.resource::<SimulationResource>().state();
            let plan = state
                .formation_relocation(FORMATION)
                .expect("approved march plan");
            assert_eq!(&plan.preview, &capture.expected.as_ref().unwrap().preview);
            assert_eq!(state.clock(), capture.before.as_ref().unwrap().clock());
            assert!(plan.preview.participants.iter().all(|assignment| {
                state
                    .unit(assignment.unit_id)
                    .is_some_and(|unit| unit.position() == assignment.origin)
                    && state.relocation_owner(assignment.unit_id) == Some(plan.id)
            }));
            let id = plan.id;
            world.resource_mut::<MarchCapture>().plan = Some(id);
            screenshot(world, "05-admitted-paused");
        }
        8 => assert!(!world.resource::<ClockControl>().is_paused()),
        10 => {
            assert!(world.resource::<ClockControl>().is_paused());
            let state = world.resource::<SimulationResource>().state();
            let plan = state.relocation_plan(capture.plan.unwrap()).unwrap();
            assert_eq!(plan.status, RelocationStatus::Completed);
            assert!(plan.preview.participants.iter().all(|assignment| {
                state
                    .unit(assignment.unit_id)
                    .is_some_and(|unit| unit.position() == assignment.destination)
            }));
            let before_cancel = state.clone();
            world.resource_mut::<MarchCapture>().before = Some(before_cancel);
            screenshot(world, "06-arrived-holding");
        }
        11 => {
            let state = world.resource::<SimulationResource>().state();
            let before = capture.before.as_ref().unwrap();
            let plan = state.relocation_plan(capture.plan.unwrap()).unwrap();
            assert_eq!(state.clock(), before.clock());
            assert_eq!(plan.status, RelocationStatus::Cancelled);
            assert!(
                plan.participants
                    .iter()
                    .all(|participant| state.relocation_owner(participant.unit_id).is_none())
            );
            assert!(state.units().eq(before.units()));
            screenshot(world, "07-cancelled-hold");
        }
        12 => choose_direct_destination(world, false),
        13..=15 => {
            let state = world.resource::<SimulationResource>().state();
            let formation = capture.direct_opening.unwrap_or(FORMATION);
            let plan = state
                .formation_relocation(formation)
                .expect("direct pointer move admitted");
            let expected = capture.expected.as_ref().unwrap();
            let before = capture.before.as_ref().unwrap();
            assert_eq!(plan.preview.request, expected.preview.request);
            assert_eq!(state.clock(), before.clock());
            assert!(state.units().eq(before.units()));
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(formation)
            );
            assert!(world.resource::<MapSelection>().units().is_empty());
            assert!(!world.resource::<RelocationUi>().drafting);
            assert_ne!(
                Some(plan.id),
                before
                    .formation_relocation(formation)
                    .map(|previous| previous.id)
            );
            assert!(
                plan.preview
                    .participants
                    .iter()
                    .all(|assignment| state.relocation_owner(assignment.unit_id) == Some(plan.id))
            );
            screenshot(
                world,
                match step {
                    13 => "08-direct-right-click-admitted",
                    14 => "09-shift-right-queued-march",
                    _ => "10-repeat-direct-replacement",
                },
            );
            if world.resource::<MarchCapture>().direct_opening.is_some() {
                assert!(
                    !world
                        .resource::<crate::hud::HudLayout>()
                        .visible(crate::hud::HudPanel::Relocation)
                );
                return;
            }
            if step < 15 {
                choose_direct_destination(world, step == 13);
            }
        }
        16 => {
            assert!(
                world
                    .resource::<crate::hud::HudLayout>()
                    .visible(crate::hud::HudPanel::Relocation)
            );
            assert!(world.resource::<RelocationUi>().tracked_plan.is_some());
            screenshot(world, "11-direct-move-inspected");
        }
        _ => {}
    }
    observation(world, &format!("step-{step}"));
}

fn advance(world: &mut World) {
    let capture = world.resource::<MarchCapture>();
    assert!(
        capture.start.elapsed().as_secs() < 240,
        "bounded native formation march capture"
    );
    if capture.frame < 70 {
        return;
    }
    let (step, phase) = (capture.step, capture.phase);
    if matches!(step, 5 | 34) && phase == 0 {
        resize(world, 1280., 720., 1.25);
    }
    if step == 25 && phase == 0 {
        world
            .resource_mut::<crate::overview::Overview>()
            .view_override = crate::overview::ViewOverride::Macro;
    }
    if step == 9 {
        let state = world.resource::<SimulationResource>().state();
        let plan = state
            .formation_relocation(FORMATION)
            .expect("admitted plan to follow");
        assert!(
            state.clock().elapsed().value() < 400,
            "ordinary movement did not settle: {plan:?}"
        );
        if plan.status != RelocationStatus::Completed {
            if phase.is_multiple_of(12) {
                observation(world, "travelling");
            }
            world.resource_mut::<MarchCapture>().phase += 1;
            return;
        }
    }
    if phase == 22 {
        check_stage(world, step);
    }
    if (matches!(step, 17 | 25..=28 | 36)
        || step == 23 && !world.resource::<MarchCapture>().command_ux
        || step == 13 && world.resource::<MarchCapture>().direct_opening.is_some())
        && phase == 30
    {
        let capture = world.resource::<MarchCapture>();
        fs::write(capture.directory.join("trace.csv"), &capture.trace).expect("native march trace");
        eprintln!(
            "Project Echelon native formation march PASS · {:?}",
            capture.start.elapsed()
        );
        world.write_message(AppExit::Success);
        return;
    }
    if step == 23 && phase == 30 {
        let state = world.resource::<SimulationResource>().state().clone();
        world.resource_mut::<MarchCapture>().before = Some(state);
    }
    let mut capture = world.resource_mut::<MarchCapture>();
    if phase == 30 || step == 9 {
        capture.step = match step {
            23 => INSPECT_SOURCE,
            INSPECT_PARENT => 24,
            _ => step + 1,
        };
        capture.phase = 0;
    } else {
        capture.phase += 1;
    }
}
