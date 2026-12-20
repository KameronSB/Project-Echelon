//! Opt-in native renderer evidence for formation relocation. All gameplay input
//! travels through production framework picking/buttons and the command queue.
//! These are framework pointer sequences, not manual OS pointer gestures.
use std::{collections::BTreeSet, fs, path::PathBuf, time::Instant};

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_core::MicroHexCoord;
use ech_sim::{
    FactionId, FormationId, GameState, HexDirection, MovementPlanSource, OrderStatus,
    RelocationCommandResult, RelocationParticipantStatus, RelocationPlanId, RelocationPreview,
    RelocationReleaseReason, RelocationRequest, RelocationStatus, TerritorialControl, UnitId,
};

use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel},
    operational_ui::FormationSelection,
    relocation::RelocationAction,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    units::micro_stacks::MicroCounterDiagnostics,
};

#[path = "relocation_probe/march.rs"]
mod march;
pub(super) use march::install_march;

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u32,
    step: u32,
    phase: u32,
    hud_step: Option<u32>,
    hud_wait: u8,
    pointer: Option<Vec2>,
    started: Instant,
    baseline: Option<GameState>,
    preview: Option<RelocationPreview>,
    plan: Option<RelocationPlanId>,
    formation: FormationId,
    hq: UnitId,
    destination: MicroHexCoord,
    invalid: MicroHexCoord,
    manual_destination: MicroHexCoord,
    last_tick: u64,
    travel_tick: u64,
    cancellation_before: Option<GameState>,
    cancelled_plan: Option<RelocationPlanId>,
    trace: String,
    checks: String,
}

#[derive(Component)]
struct Caption;

pub(super) fn install(app: &mut App, directory: PathBuf) {
    app.insert_resource(Probe {
        directory,
        frame: 0,
        step: 0,
        phase: 0,
        hud_step: None,
        hud_wait: 0,
        pointer: None,
        started: Instant::now(),
        baseline: None,
        preview: None,
        plan: None,
        formation: FormationId::new(115),
        hq: UnitId::new(1290),
        destination: MicroHexCoord::new(0, 0),
        invalid: MicroHexCoord::new(0, 0),
        manual_destination: MicroHexCoord::new(0, 0),
        last_tick: u64::MAX,
        travel_tick: 0,
        cancellation_before: None,
        cancelled_plan: None,
        trace: "frame,step,tick,plan,plan_status,unit,role,regiment,q,r,target_q,target_r,participant_status,owner,order\n".into(),
        checks: "Project Echelon formation relocation native verification\nInput provenance: framework cursor and ButtonInput through production dispatch; no manual OS input.\nProduction scenario is preserved; no positions, simulation clock or orders are assigned by this probe.\n".into(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, begin)
    .add_session_systems(Last, route)
    .add_systems(
        PreUpdate,
        framework_input
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
}

fn begin(world: &mut World) {
    world.resource_mut::<Probe>().frame += 1;
    if world.resource::<Probe>().frame != 1 {
        return;
    }
    let directory = world.resource::<Probe>().directory.clone();
    fs::create_dir_all(directory).expect("relocation evidence directory");
    let state = world.resource::<SimulationResource>().state();
    assert!(world.resource::<ClockControl>().is_paused());
    let formation = world.resource::<Probe>().formation;
    let hq = state
        .oob()
        .formation(formation)
        .and_then(ech_sim::FormationRecord::hq_unit)
        .expect("the unmodified standard scenario has the independent Brigade HQ");
    let origin = state.unit(hq).expect("physical HQ").position();
    let invalid = state
        .map()
        .iter()
        .filter(|tile| !tile.is_traversable())
        .min_by_key(|tile| (origin.distance_to(tile.coordinate()), tile.coordinate()))
        .expect("scenario contains an invalid HQ destination")
        .coordinate();
    let baseline = state.clone();
    {
        let mut probe = world.resource_mut::<Probe>();
        probe.baseline = Some(baseline);
        probe.hq = hq;
        probe.invalid = invalid;
    }
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set(1920., 1080.);
    }
    world
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale = 1.;
    world
        .resource_mut::<crate::overview::Overview>()
        .force_micro();
    world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = 0.48;
        }
    }
    focus(world, origin);
    world.spawn((
        Caption,
        Text::new("Project Echelon / relocation verification"),
        TextFont {
            font_size: FontSize::Px(17.),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(12.),
            left: px(410.),
            max_width: px(720.),
            padding: UiRect::all(px(8.)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.025, 0.04, 0.92)),
        GlobalZIndex(100),
        bevy::ui::FocusPolicy::Pass,
    ));
}

fn world_position(world: &World, coordinate: MicroHexCoord) -> Vec3 {
    let center = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = world
        .resource::<SimulationResource>()
        .tile(coordinate)
        .map(|tile| crate::terrain::elevation_to_world_height(tile.elevation()))
        .unwrap_or(0.);
    Vec3::new(center.x, height + 0.02, center.y)
}

fn focus(world: &mut World, coordinate: MicroHexCoord) {
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(world_position(world, coordinate));
}

fn map_point(world: &mut World, coordinate: MicroHexCoord) -> Option<Vec2> {
    let position = world_position(world, coordinate);
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .ok()?;
    camera
        .world_to_viewport(transform, position)
        .ok()
        .map(|point| point / world.resource::<UiScale>().0)
}

fn button_point<T: Component + PartialEq>(world: &mut World, wanted: T) -> Option<Vec2> {
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    world
        .query::<(
            &T,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Node,
            Option<&bevy::ui::CalculatedClip>,
        )>()
        .iter(world)
        .find(|(action, computed, transform, visibility, node, clip)| {
            **action == wanted
                && computed.size().min_element() > 0.
                && visibility.get()
                && node.display != Display::None
                && crate::ui_theme::ui_node_contains_point(
                    computed,
                    transform,
                    *clip,
                    transform.affine().translation,
                )
        })
        .map(|(_, _, transform, _, _, _)| transform.affine().translation / scale)
}

fn hq_point(world: &World) -> Option<Vec2> {
    let hq = world.resource::<Probe>().hq;
    world
        .resource::<MicroCounterDiagnostics>()
        .counters
        .iter()
        .find(|counter| counter.headquarters == Some(hq))
        .map(|counter| counter.rect.center())
}

fn target_point(world: &mut World, step: u32) -> Option<Vec2> {
    match step {
        0 | 20 | 25 => hq_point(world),
        1 | 4 | 12 | 17 => button_point(world, RelocationAction::Begin),
        2 => map_point(world, world.resource::<Probe>().invalid),
        3 => None,
        5 | 13 | 18 => map_point(world, world.resource::<Probe>().destination),
        6 | 14 => button_point(world, RelocationAction::AutoFace),
        7 | 15 | 19 => button_point(world, RelocationAction::Confirm),
        8 => button_point(world, ClockButtonAction::SelectSpeed(SpeedLevel::Three)),
        9 | 11 | 22 | 24 | 27 | 29 => button_point(world, ClockButtonAction::PauseToggle),
        30 => button_point(world, RelocationAction::CancelPlan),
        21 => map_point(world, world.resource::<Probe>().manual_destination),
        _ => None,
    }
}

fn framework_input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    let probe = world.resource::<Probe>();
    let (frame, step, phase) = (probe.frame, probe.step, probe.phase);
    let active = frame >= 70 && (8..=10).contains(&phase)
        || frame >= 70 && matches!(step, 0 | 25) && (12..=14).contains(&phase);
    let press = phase == 8 || matches!(step, 0 | 25) && phase == 12;
    let release = phase == 10 || matches!(step, 0 | 25) && phase == 14;
    if frame >= 70 && step == 3 && phase == 8 {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
    }
    if active && press {
        let point = target_point(world, step);
        if !matches!(step, 3 | 10 | 23 | 26 | 28) {
            assert!(
                point.is_some(),
                "step {step}: visible production pointer target"
            );
        }
        world.resource_mut::<Probe>().pointer = point;
    }
    let point = active.then(|| world.resource::<Probe>().pointer).flatten();
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        if point.is_some() && !window.focused {
            eprintln!("Project Echelon probe supplies window focus for the pointer gesture");
            window.bypass_change_detection().focused = true;
        }
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|point| point * scale));
    }
    if active && point.is_some() {
        let button = if matches!(step, 2 | 5 | 13 | 18 | 21) {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        if !press {
            mouse.clear();
        }
        if release {
            mouse.release(button);
        }
    }
}

fn choose_destination(world: &mut World) {
    let probe = world.resource::<Probe>();
    let state = world.resource::<SimulationResource>().state();
    let origin = state.unit(probe.hq).expect("physical HQ").position();
    let mut candidates = state
        .map()
        .iter()
        .filter(|tile| {
            tile.is_traversable()
                && state.control_at(tile.coordinate())
                    == Some(TerritorialControl::Controlled(FactionId::SideA))
                && (2..=6).contains(&origin.distance_to(tile.coordinate()))
                && state.occupants_at(tile.coordinate()).is_empty()
        })
        .map(|tile| tile.coordinate())
        .collect::<Vec<_>>();
    candidates.sort_by_key(|cell| (origin.distance_to(*cell), *cell));
    let started = Instant::now();
    let mut attempts = 0;
    let preview = candidates
        .into_iter()
        .take(64)
        .find_map(|hq_destination| {
            attempts += 1;
            state
                .preview_player_march(
                    RelocationRequest {
                        issuing_faction: FactionId::SideA,
                        formation: probe.formation,
                        hq_destination,
                        facing: state
                            .automatic_march_facing(
                                probe.formation,
                                FactionId::SideA,
                                hq_destination,
                                false,
                            )
                            .ok()?,
                    },
                    false,
                )
                .ok()
                .filter(|review| review.march.excluded.is_empty())
                .map(|review| review.march.preview)
        })
        .expect("bounded probe candidate search finds a complete rear-area preview");
    let baseline = state.clone();
    let mut probe = world.resource_mut::<Probe>();
    probe.checks.push_str(&format!("Destination setup: {attempts} bounded read-only preview attempts in {} us; accepted preview work {:?}; HQ {:?}; exact assignments {:?}\n",
        started.elapsed().as_micros(), preview.work, preview.request.hq_destination, preview.participants));
    probe.destination = preview.request.hq_destination;
    probe.preview = Some(preview);
    probe.baseline = Some(baseline);
    focus(world, world.resource::<Probe>().destination);
}

fn screenshot(world: &mut World, name: &str) {
    checkpoint(world);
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
                .expect("probe image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write native relocation capture");
        });
    eprintln!("Project Echelon relocation capture: {name}");
}

fn checkpoint(world: &World) {
    let probe = world.resource::<Probe>();
    fs::write(
        probe.directory.join("authoritative-trace.csv"),
        &probe.trace,
    )
    .expect("write authoritative trace");
    fs::write(probe.directory.join("assertions.txt"), &probe.checks)
        .expect("write relocation assertions");
}

fn trace(world: &mut World) {
    let probe = world.resource::<Probe>();
    let state = world.resource::<SimulationResource>().state();
    let tick = state.clock().elapsed().value();
    if let Some(id) = probe.cancelled_plan {
        let plan = state
            .relocation_plan(id)
            .expect("cancelled history retained");
        assert_eq!(plan.status, RelocationStatus::Cancelled);
        for participant in &plan.participants {
            assert_ne!(state.relocation_owner(participant.unit_id), Some(id));
            if let Some(order) = state.order(participant.unit_id)
                && order.source() == (MovementPlanSource::FormationRelocation { plan_id: id })
            {
                assert_eq!(order.status(), OrderStatus::Cancelled);
                assert!(
                    order.active_route().is_none() && order.waypoint_count() == 0,
                    "cancelled relocation must never restore its stale route"
                );
            }
        }
    }
    if tick == probe.last_tick && probe.phase != 16 {
        return;
    }
    let mut rows = String::new();
    if let Some(plan) = probe.plan.and_then(|id| state.relocation_plan(id)) {
        for participant in &plan.participants {
            let unit = state
                .unit(participant.unit_id)
                .expect("admitted unit remains on map in this scene");
            let assignment = plan
                .preview
                .participants
                .iter()
                .find(|a| a.unit_id == unit.id())
                .expect("assignment");
            let order = state
                .order(unit.id())
                .map(|order| format!("{order:?}"))
                .unwrap_or_default()
                .replace('"', "'");
            rows.push_str(&format!(
                "{},{},{tick},{:?},{:?},{},{:?},{},{},{},{},{},\"{:?}\",\"{:?}\",\"{order}\"\n",
                probe.frame,
                probe.step,
                plan.id,
                plan.status,
                unit.id(),
                unit.role(),
                assignment.formation,
                unit.position().q(),
                unit.position().r(),
                participant.destination.q(),
                participant.destination.r(),
                participant.status,
                state.relocation_owner(unit.id())
            ));
        }
    }
    let mut probe = world.resource_mut::<Probe>();
    probe.last_tick = tick;
    probe.trace.push_str(&rows);
}

fn verify(world: &mut World, step: u32) {
    let state = world.resource::<SimulationResource>().state();
    let probe = world.resource::<Probe>();
    let mut record_plan = None;
    match step {
        0 | 25 => assert_eq!(
            world.resource::<FormationSelection>().selected(),
            Some(probe.formation),
            "HQ double-click uses canonical whole formation selection"
        ),
        1..=6 | 12..=14 | 17..=18 => {
            assert_eq!(
                Some(state),
                probe.baseline.as_ref(),
                "preview interaction must not change authoritative state"
            );
            assert!(world.resource::<CommandQueue>().is_empty());
            if step == 2 {
                let ui = world.resource::<crate::relocation::RelocationUi>();
                assert_eq!(ui.destination, Some(probe.invalid));
                assert!(ui.preview.is_none());
                assert!(
                    ui.feedback.contains("destination"),
                    "specific rejection feedback: {}",
                    ui.feedback
                );
                assert!(
                    state
                        .preview_formation_march(RelocationRequest {
                            issuing_faction: FactionId::SideA,
                            formation: probe.formation,
                            hq_destination: probe.invalid,
                            facing: HexDirection::East,
                        })
                        .is_err()
                );
            }
            if step == 3 {
                assert!(
                    !world.resource::<crate::relocation::RelocationUi>().drafting,
                    "Escape cancels only the relocation draft"
                );
                assert_eq!(
                    world.resource::<FormationSelection>().selected(),
                    Some(probe.formation)
                );
            }
            if matches!(step, 6 | 14 | 18) {
                assert_eq!(
                    world
                        .resource::<crate::relocation::RelocationUi>()
                        .preview
                        .as_ref(),
                    probe.preview.as_ref()
                );
            }
        }
        7 | 15 | 19 => {
            let Some(Ok(RelocationCommandResult::Accepted { plan_id })) =
                world.resource::<CommandOutcome>().relocation_result
            else {
                panic!(
                    "step {step}: UI confirmation admission {:?}",
                    world.resource::<CommandOutcome>()
                );
            };
            let plan = state.relocation_plan(plan_id).expect("admitted plan");
            let preview = probe.preview.as_ref().expect("expected preview");
            assert_eq!(
                &plan.preview, preview,
                "UI and authoritative preview share exact rules"
            );
            assert!(world.resource::<ClockControl>().is_paused());
            for participant in &plan.participants {
                assert_eq!(state.relocation_owner(participant.unit_id), Some(plan_id));
                assert_eq!(
                    state.unit(participant.unit_id).map(ech_sim::Unit::position),
                    probe
                        .baseline
                        .as_ref()
                        .and_then(|before| before.unit(participant.unit_id))
                        .map(ech_sim::Unit::position)
                );
            }
            record_plan = Some(plan_id);
        }
        10 => {
            let plan = state
                .relocation_plan(probe.plan.expect("plan"))
                .expect("retained plan");
            assert_eq!(plan.status, RelocationStatus::Completed);
            assert!(plan.participants.iter().all(|participant| {
                participant.status == RelocationParticipantStatus::Arrived
                    && state
                        .unit(participant.unit_id)
                        .is_some_and(|unit| unit.position() == participant.destination)
            }));
            assert!(state.clock().elapsed().value() > 0);
        }
        27 => assert!(!world.resource::<ClockControl>().is_paused()),
        29 => {
            assert!(world.resource::<ClockControl>().is_paused());
            let (advanced, remaining) = cancellation_progress(state, probe);
            assert!(
                advanced > 0 && remaining > 0,
                "pause after real progress, before all participants arrive"
            );
        }
        30 => {
            let id = probe.plan.expect("plan");
            let plan = state.relocation_plan(id).expect("retained cancelled plan");
            let before = probe
                .cancellation_before
                .as_ref()
                .expect("paused pre-cancel snapshot");
            assert_eq!(
                state.clock(),
                before.clock(),
                "cancellation is checked while paused"
            );
            assert_eq!(plan.status, RelocationStatus::Cancelled);
            assert!(
                plan.participants
                    .iter()
                    .all(|participant| state.relocation_owner(participant.unit_id) != Some(id))
            );
            assert_eq!(
                state.units().collect::<Vec<_>>(),
                before.units().collect::<Vec<_>>(),
                "cancelling does not restore old positions or modify physical units"
            );
            assert_eq!(
                state.oob(),
                before.oob(),
                "cancellation preserves actual hierarchy"
            );
            for unit in before.units() {
                let old_order = before.order(unit.id());
                if before.relocation_owner(unit.id()) == Some(id)
                    && old_order.is_some_and(|order| {
                        order.source() == (MovementPlanSource::FormationRelocation { plan_id: id })
                    })
                {
                    let order = state.order(unit.id()).expect("cancelled order retained");
                    assert_eq!(order.source(), old_order.expect("owned order").source());
                    assert_eq!(order.status(), OrderStatus::Cancelled);
                    assert!(
                        order.active_route().is_none() && order.waypoint_count() == 0,
                        "only current plan-owned routes are cleared; no old queue restored"
                    );
                } else {
                    assert_eq!(
                        state.order(unit.id()),
                        old_order,
                        "unrelated or superseding routes are untouched"
                    );
                    assert_eq!(
                        state.relocation_owner(unit.id()),
                        before.relocation_owner(unit.id())
                    );
                }
            }
            for other in before.relocation_plans().filter(|plan| plan.id != id) {
                assert_eq!(state.relocation_plan(other.id), Some(other));
            }
            assert_eq!(
                state.work_diagnostics().movement_searches,
                before.work_diagnostics().movement_searches,
                "cancel does not reroute participants"
            );
            assert!(state.validate_movement_order_index().is_ok());
        }
        20 => assert_eq!(
            world
                .resource::<crate::selection::MapSelection>()
                .units()
                .iter()
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([probe.hq])
        ),
        21 | 23 => {
            let plan = state
                .relocation_plan(probe.plan.expect("plan"))
                .expect("retained plan");
            assert_eq!(
                state.relocation_owner(probe.hq),
                None,
                "later manual order must release relocation ownership"
            );
            assert!(
                plan.participants
                    .iter()
                    .any(|participant| participant.unit_id == probe.hq
                        && participant.status
                            == RelocationParticipantStatus::Released(
                                RelocationReleaseReason::ManualOrder
                            ))
            );
        }
        _ => {}
    }
    let tick = state.clock().elapsed().value();
    let timing = if matches!(step, 6 | 14 | 18) {
        let ui = world.resource::<crate::relocation::RelocationUi>();
        Some((
            ui.preview_micros,
            ui.preview.as_ref().map(|preview| preview.work),
        ))
    } else {
        None
    };
    let mut probe = world.resource_mut::<Probe>();
    if let Some(id) = record_plan {
        probe.plan = Some(id);
    }
    if step == 30 {
        probe.cancelled_plan = probe.plan;
        probe.checks.push_str("PASS in-transit cancellation: all physical units and hierarchy unchanged; only current owned routes cleared, other routes/plans preserved, zero new movement searches. Cancelled ownership/routes checked on every subsequent native frame.\n");
    }
    let plan = probe.plan;
    probe.checks.push_str(&format!(
        "PASS step {step}, tick {tick}, retained plan {plan:?}\n"
    ));
    if let Some((micros, work)) = timing {
        probe.checks.push_str(&format!(
            "Production UI preview step {step}: {micros} us; work {work:?}\n"
        ));
    }
}

/// Observe actual coordinates, not route progress or a synthetic arrival flag.
fn cancellation_progress(state: &GameState, probe: &Probe) -> (usize, usize) {
    let plan = state
        .relocation_plan(probe.plan.expect("admitted second plan"))
        .expect("plan");
    assert_eq!(
        plan.status,
        RelocationStatus::Moving,
        "second plan must still be travelling for cancellation evidence"
    );
    let advanced = plan
        .preview
        .participants
        .iter()
        .filter(|assignment| {
            state
                .unit(assignment.unit_id)
                .is_some_and(|unit| unit.position() != assignment.origin)
        })
        .count();
    let remaining = plan
        .participants
        .iter()
        .filter(|participant| {
            state
                .unit(participant.unit_id)
                .is_some_and(|unit| unit.position() != participant.destination)
        })
        .count();
    (advanced, remaining)
}

fn title(step: u32) -> &'static str {
    match step {
        0 => "Select Brigade by physical HQ double-click",
        1..=3 => "Reject a hostile/impassable HQ destination; Escape cancels preview",
        4..=6 => "Preview exact HQ and regimental destinations; face East",
        7..=9 => "Confirm while paused, select Speed 3, resume ordinary travel",
        10 => "Ordinary travel; waiting for every admitted participant to physically arrive",
        11 => "All admitted participants physically arrived",
        12..=16 => "Preview and admit a second deployment for cancellation during real travel",
        17..=21 => {
            "Admit another plan; single-select physical HQ and right-click a manual destination"
        }
        25..=26 => "Reinspect the retained stalled plan and its released participant",
        27..=28 => "Resume the second deployment; wait for physical progress before cancellation",
        29 => "Pause ordinary travel after real progress, with destinations still outstanding",
        30 => "Cancel the travelling plan; keep actual positions and clear only its owned routes",
        _ => "Run ordinary ticks and prove relocation never reclaims the manually overridden HQ",
    }
}

fn route(world: &mut World) {
    let probe = world.resource::<Probe>();
    let (frame, step, phase) = (probe.frame, probe.step, probe.phase);
    assert!(
        probe.started.elapsed().as_secs() < 300,
        "bounded native relocation probe exceeded five minutes"
    );
    if frame < 70 {
        return;
    }
    if matches!(step, 1 | 4 | 12 | 17 | 30) && world.resource::<Probe>().hud_step != Some(step) {
        if !world
            .resource::<crate::hud::HudLayout>()
            .visible(crate::hud::HudPanel::Menu)
        {
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
            return;
        }
        assert!(
            crate::hud_probe::click_hud_button(world, "Relocate formation"),
            "the rendered Relocate formation button is available before step {step}"
        );
        let mut probe = world.resource_mut::<Probe>();
        probe.hud_step = Some(step);
        probe.hud_wait = 20;
        probe.checks.push_str(&format!("HUD step {step}: rendered Relocate formation button through production handler; twenty layout frames before body input.\n"));
    }
    if world.resource::<Probe>().hud_wait > 0 {
        world.resource_mut::<Probe>().hud_wait -= 1;
        return;
    }
    trace(world);
    if step == 9 && phase == 11 {
        screenshot(world, "travel-start");
    }
    if matches!(step, 7 | 15 | 19) && phase == 8 {
        assert!(
            !world.resource::<CommandQueue>().is_empty(),
            "confirmation queues at the existing frame boundary"
        );
        let ui = world.resource::<crate::relocation::RelocationUi>();
        assert!(
            ui.queued && ui.feedback.contains("Queued"),
            "queued feedback is visible while paused"
        );
        let message = ui.feedback.clone();
        world
            .resource_mut::<Probe>()
            .checks
            .push_str(&format!("Queued feedback at step {step}: {message}\n"));
    }
    if phase == 0 {
        for mut text in world
            .query_filtered::<&mut Text, With<Caption>>()
            .iter_mut(world)
        {
            text.0 = format!(
                "Project Echelon / framework pointer verification\n{}",
                title(step)
            );
        }
        match step {
            2 => focus(world, world.resource::<Probe>().invalid),
            4 | 12 | 17 => choose_destination(world),
            20 => {
                let hq = world.resource::<Probe>().hq;
                let origin = world
                    .resource::<SimulationResource>()
                    .unit(hq)
                    .expect("HQ")
                    .position();
                focus(world, origin);
                let state = world.resource::<SimulationResource>().state();
                let destination = origin
                    .checked_neighbours()
                    .expect("bounded coordinates")
                    .into_iter()
                    .find(|cell| {
                        state
                            .map()
                            .get(*cell)
                            .is_some_and(|tile| tile.is_traversable())
                            && state.control_at(*cell)
                                == Some(TerritorialControl::Controlled(FactionId::SideA))
                            && state.occupants_at(*cell).is_empty()
                    })
                    .expect("free adjacent manual destination");
                world.resource_mut::<Probe>().manual_destination = destination;
            }
            23 => {
                world.resource_mut::<Probe>().travel_tick = world
                    .resource::<SimulationResource>()
                    .clock()
                    .elapsed()
                    .value()
            }
            25 => {
                let hq = world.resource::<Probe>().hq;
                let position = world
                    .resource::<SimulationResource>()
                    .unit(hq)
                    .expect("retained physical HQ")
                    .position();
                focus(world, position);
            }
            _ => {}
        }
    }
    if step == 10 {
        let state = world.resource::<SimulationResource>().state();
        let plan = state
            .relocation_plan(world.resource::<Probe>().plan.expect("admitted plan"))
            .expect("plan");
        assert!(
            state.clock().elapsed().value() < 500,
            "ordinary travel did not complete: {plan:?}"
        );
        if plan.status != RelocationStatus::Completed {
            if phase.is_multiple_of(30) {
                screenshot(
                    world,
                    &format!("travel-{:04}", state.clock().elapsed().value()),
                );
            }
            world.resource_mut::<Probe>().phase += 1;
            return;
        }
        verify(world, step);
        for mut text in world
            .query_filtered::<&mut Text, With<Caption>>()
            .iter_mut(world)
        {
            text.0 = "Project Echelon / framework pointer verification\nAll admitted participants physically arrived at their exact retained destinations".into();
        }
        world.resource_mut::<Probe>().step += 1;
        world.resource_mut::<Probe>().phase = 0;
        return;
    }
    if step == 23 {
        if world
            .resource::<SimulationResource>()
            .clock()
            .elapsed()
            .value()
            < world.resource::<Probe>().travel_tick + 8
        {
            world.resource_mut::<Probe>().phase += 1;
            return;
        }
        verify(world, step);
        world.resource_mut::<Probe>().step += 1;
        world.resource_mut::<Probe>().phase = 0;
        return;
    }
    if step == 28 {
        let state = world.resource::<SimulationResource>().state();
        let probe = world.resource::<Probe>();
        let plan = state
            .relocation_plan(probe.plan.expect("second plan"))
            .expect("plan");
        assert!(
            state.clock().elapsed().value() < plan.issued_at.value() + 200,
            "second deployment made no bounded physical progress"
        );
        let (advanced, remaining) = cancellation_progress(state, probe);
        if advanced == 0 {
            world.resource_mut::<Probe>().phase += 1;
            return;
        }
        assert!(
            remaining > 0,
            "cancellation evidence requires unfinished travel"
        );
        let tick = state.clock().elapsed().value();
        let mut probe = world.resource_mut::<Probe>();
        probe.checks.push_str(&format!("PASS second deployment physically advanced before cancellation: tick {tick}, {advanced} advanced, {remaining} still away from destination.\n"));
        probe.step = 29;
        probe.phase = 0;
        return;
    }
    if phase == 16 {
        verify(world, step);
        if step == 29 {
            let state = world.resource::<SimulationResource>().state();
            let (advanced, remaining) = cancellation_progress(state, world.resource::<Probe>());
            let before = state.clone();
            let mut probe = world.resource_mut::<Probe>();
            probe.checks.push_str(&format!("Paused pre-cancellation snapshot: tick {}, {advanced} participants advanced, {remaining} destinations outstanding.\n", before.clock().elapsed().value()));
            probe.cancellation_before = Some(before);
        }
        match step {
            0 => screenshot(world, "00-brigade-selected"),
            2 => screenshot(world, "01-rejected-destination"),
            6 => screenshot(world, "02-destination-facing-preview"),
            7 => screenshot(world, "03-accepted-paused"),
            11 => screenshot(world, "04-arrived-all-participants"),
            29 => screenshot(world, "05a-partial-travel-before-cancel"),
            30 => screenshot(world, "05b-plan-cancelled-in-transit"),
            21 => screenshot(world, "06-manual-override-paused"),
            24 => screenshot(world, "07-manual-override-retained"),
            25 => screenshot(world, "08-stalled-plan-inspectable"),
            _ => {}
        }
    }
    if step == 26 && phase >= 16 {
        checkpoint(world);
        eprintln!(
            "Project Echelon relocation native PASS: production framework selection, preview/rejection, paused admission, ordinary travel/all-participant arrival, cancellation after physical progress and manual override; elapsed {:?}",
            world.resource::<Probe>().started.elapsed()
        );
        world.write_message(AppExit::Success);
        return;
    }
    let mut probe = world.resource_mut::<Probe>();
    if phase >= 25 {
        probe.step = match step {
            15 => 27,
            30 => 17,
            _ => step + 1,
        };
        probe.phase = 0;
    } else {
        probe.phase += 1;
    }
}
