//! Optional native evidence: framework pointer input through ordinary widgets,
//! picking, command admission and clock. No OS gestures or authoritative writes.
use super::{ObjectiveAction, ObjectiveTool};
use crate::{
    clock::{ClockButtonAction, ClockControl, SpeedLevel},
    simulation::{CommandQueue, SimulationResource},
};
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::{fs, path::PathBuf, time::Instant};

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u64,
    stage: u8,
    stage_frame: u64,
    hud_stage: Option<u8>,
    pointer: Option<Vec2>,
    scroll: Option<(Vec2, f32)>,
    toolbar_scroll_attempts: u8,
    toolbar_prepared: Option<u8>,
    baseline: Option<ech_sim::GameState>,
    camera_baseline: Option<ech_sim::GameState>,
    last_tick: u64,
    trace: String,
    started: Instant,
    contact: bool,
    captured_at: Option<u64>,
    manual_unit: Option<ech_sim::UnitId>,
    manual_destination: Option<ech_core::MicroHexCoord>,
    manual_order: Option<ech_sim::MovementOrder>,
}
pub(super) fn install(app: &mut App, directory: PathBuf) {
    app.insert_resource(Probe { directory, frame:0, stage:0, stage_frame:0, hud_stage:None, pointer:None, scroll:None, toolbar_scroll_attempts:0, toolbar_prepared:None, baseline:None, camera_baseline:None,
        last_tick:u64::MAX, trace:"Project Echelon Objective-driven Frontline Orders v1 native evidence\nInput: framework pointer events through normal UI and map picking; no manual OS gestures. Camera-only probe poses use existing presentation projection controls.\n".into(), started:Instant::now(), contact:false, captured_at:None, manual_unit:None, manual_destination:None, manual_order:None })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus).before(crate::ui_theme::route_ui_input))
        .add_systems(Last, route.in_set(crate::timing_capture::ProbeFrameComplete));
}
fn button_point(world: &mut World, entity: Entity) -> Option<Vec2> {
    if !crate::hud_probe::rendered_entity(world, entity) {
        return None;
    }
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    let node = world.get::<ComputedNode>(entity)?;
    if node.size().min_element() <= 0. {
        return None;
    }
    if !world.get::<InheritedVisibility>(entity)?.get()
        || world.get::<Node>(entity)?.display == Display::None
    {
        return None;
    }
    let transform = world.get::<UiGlobalTransform>(entity)?;
    let point = transform.affine().translation;
    crate::ui_theme::ui_node_contains_point(
        node,
        transform,
        world.get::<bevy::ui::CalculatedClip>(entity),
        point,
    )
    .then_some(point / scale)
}

/// Reuse the accepted objective control probe without installing the separate
/// V2 objective-demo authority into the V3 encounter.
fn context(world: &World) -> Option<crate::simulation::ObjectiveDemoContext> {
    let simulation = world.get_resource::<SimulationResource>()?;
    simulation.objective_demo.or_else(|| {
        let binding = world
            .get_resource::<crate::session::V3PlayablePresentation>()?
            .0
            .as_ref()?;
        let encounter = simulation.state().playable_encounter()?;
        let source = simulation
            .state()
            .front_line_order_for_formation(encounter.player_formation)?;
        Some(crate::simulation::ObjectiveDemoContext {
            player_formation: encounter.player_formation,
            player_source: source.id(),
            focus: binding.target,
            hold_target: binding.target,
            capture_target: ech_sim::V3_PLAYABLE_CAPTURE_TARGET,
        })
    })
}

fn v3(world: &World) -> bool {
    crate::session::active_scenario(world) == Some(crate::session::Scenario::ItalyV3Playable)
}
fn input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    let probe = world.resource::<Probe>();
    let (stage, offset) = (probe.stage, probe.frame.saturating_sub(probe.stage_frame));
    let active =
        matches!(stage,2..=6|8..=11|13|14|16|18|19|34..=39|41..=45) && (8..=10).contains(&offset);
    if active && offset == 8 {
        let point = if matches!(stage, 3 | 11 | 39) {
            let simulation = world.resource::<SimulationResource>();
            let context = context(world).expect("loaded objective probe context");
            let cell = if stage == 39 {
                world
                    .resource::<Probe>()
                    .manual_destination
                    .expect("manual destination")
            } else if stage == 3 {
                context.hold_target
            } else {
                context.capture_target
            };
            let position =
                crate::offensive::world_cell(simulation.state(), cell).expect("loaded target");
            world
                .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
                .single(world)
                .ok()
                .and_then(|(camera, transform)| camera.world_to_viewport(transform, position).ok())
                .map(|point| point / world.resource::<UiScale>().0)
        } else if matches!(stage, 34..=37) {
            let unit = world
                .resource::<Probe>()
                .manual_unit
                .expect("manual holder");
            let group = unit_group(world, unit);
            let wanted = match stage {
                34 => group.map(crate::counter_access::AccessAction::Open),
                35 => group.map(crate::counter_access::AccessAction::Group),
                36 => Some(crate::counter_access::AccessAction::Unit(unit)),
                _ => Some(crate::counter_access::AccessAction::Close),
            };
            wanted
                .and_then(|wanted| access_point(world, wanted))
                .or_else(|| {
                    (stage == 36 && group.is_none())
                        .then(|| unit_point(world, unit))
                        .flatten()
                })
        } else if stage == 41 {
            crate::oob_panel::probe_formation_row_point(
                world,
                context(world)
                    .expect("objective probe context")
                    .player_formation,
            )
        } else {
            let entity = if stage == 2 {
                world
                    .query::<(Entity, &crate::toolbar::ToolbarAction)>()
                    .iter(world)
                    .find_map(|(entity, action)| {
                        (*action == crate::toolbar::ToolbarAction::AddObjective).then_some(entity)
                    })
            } else if matches!(stage, 38 | 42 | 43 | 44) {
                let wanted = match stage {
                    38 => crate::toolbar::ToolbarAction::Move,
                    42 => crate::toolbar::ToolbarAction::SelectCommandedFormation,
                    43 => crate::toolbar::ToolbarAction::FrontLine,
                    _ => crate::toolbar::ToolbarAction::AddObjective,
                };
                world
                    .query::<(Entity, &crate::toolbar::ToolbarAction)>()
                    .iter(world)
                    .find_map(|(entity, action)| (*action == wanted).then_some(entity))
            } else if stage == 19 {
                crate::session::encounter_restart_button(world)
            } else if matches!(stage, 5 | 6 | 8 | 14 | 16) {
                let wanted = if stage == 5 {
                    ClockButtonAction::SelectSpeed(SpeedLevel::Three)
                } else {
                    ClockButtonAction::PauseToggle
                };
                world
                    .query::<(Entity, &ClockButtonAction)>()
                    .iter(world)
                    .find_map(|(entity, action)| (*action == wanted).then_some(entity))
            } else {
                let wanted = match stage {
                    4 | 13 => ObjectiveAction::Confirm,
                    9 => ObjectiveAction::Edit,
                    10 => ObjectiveAction::Capture,
                    18 | 45 => ObjectiveAction::Clear,
                    _ => unreachable!(),
                };
                world
                    .query::<(Entity, &ObjectiveAction)>()
                    .iter(world)
                    .find_map(|(entity, action)| (*action == wanted).then_some(entity))
            };
            entity.and_then(|entity| button_point(world, entity))
        };
        assert!(
            point.is_some(),
            "production input target unavailable at stage {stage}"
        );
        world.resource_mut::<Probe>().pointer = point;
    }
    let point = active.then(|| world.resource::<Probe>().pointer).flatten();
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|p| p * scale));
    }
    if let Some((point, lines)) = world.resource_mut::<Probe>().scroll.take() {
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window
                .bypass_change_detection()
                .set_cursor_position(Some(point * scale));
        }
        world
            .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
            .delta
            .y = lines;
    }
    if active && point.is_some() {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        let button = if stage == 39 {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        mouse.press(button);
        if offset != 8 {
            mouse.clear();
        }
        if offset == 10 {
            mouse.release(button);
        }
    }
}
fn stage(world: &mut World, stage: u8) {
    let mut probe = world.resource_mut::<Probe>();
    probe.stage = stage;
    probe.stage_frame = probe.frame;
    probe.toolbar_scroll_attempts = 0;
    probe.toolbar_prepared = None;
    probe.trace.push_str(&format!("stage={stage}\n"));
}
/// Reach the retained toolbar action through its ordinary visible scroll face.
fn prepare_toolbar_action(world: &mut World, stage: u8) -> bool {
    let wanted = match stage {
        43 => crate::toolbar::ToolbarAction::FrontLine,
        44 => crate::toolbar::ToolbarAction::AddObjective,
        _ => return true,
    };
    if world.resource::<Probe>().toolbar_prepared == Some(stage) {
        return true;
    }
    let (frame, ready_after, attempts) = {
        let probe = world.resource::<Probe>();
        (
            probe.frame,
            probe.stage_frame,
            probe.toolbar_scroll_attempts,
        )
    };
    if frame < ready_after {
        return false;
    }
    let entity = world
        .query::<(Entity, &crate::toolbar::ToolbarAction)>()
        .iter(world)
        .find_map(|(entity, action)| (*action == wanted).then_some(entity))
        .expect("ordinary retained toolbar action");
    if crate::hud_probe::rendered_entity(world, entity) {
        world.resource_mut::<Probe>().toolbar_prepared = Some(stage);
        return true;
    }
    assert!(
        attempts < 8,
        "stage {stage} toolbar action remains unavailable after bounded framework scrolling"
    );
    assert!(
        world
            .get::<crate::ui_theme::UiButtonEnabled>(entity)
            .is_some_and(|enabled| enabled.0),
        "stage {stage} requires the canonical enabled toolbar action"
    );
    let rect = world
        .resource::<crate::hud::HudLayout>()
        .rect(crate::hud::HudPanel::Toolbar)
        .expect("visible contextual toolbar scroll face");
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("ordinary primary window")
        .scale_factor()
        * world.resource::<UiScale>().0;
    let target_y = world
        .get::<UiGlobalTransform>(entity)
        .expect("laid out toolbar action")
        .affine()
        .translation
        .y
        / scale;
    let lines = ((rect.center().y - target_y) / 28.).clamp(-2., 2.);
    let mut probe = world.resource_mut::<Probe>();
    probe.scroll = Some((rect.center(), lines));
    probe.toolbar_scroll_attempts += 1;
    probe.stage_frame = frame + 20;
    probe.trace.push_str(&format!(
        "hud_stage={stage}; toolbar_scroll_attempt={}; framework_wheel={lines}; visible_toolbar_center={:?}; layout_wait_frames=20\n",
        attempts + 1,
        rect.center()
    ));
    false
}
fn assert_draft_target(
    world: &World,
    source: ech_sim::FrontLineOrderId,
    target: ech_core::MicroHexCoord,
) {
    let tool = world.resource::<ObjectiveTool>();
    assert!(tool.drawing);
    assert_eq!(tool.source, Some(source));
    assert_eq!(tool.target, Some(target));
    assert_eq!(
        tool.preview.as_ref().unwrap().request.objective.target,
        target
    );
    assert_eq!(
        world
            .resource::<crate::operational_ui::FormationSelection>()
            .selected(),
        Some(
            context(world)
                .expect("objective probe context")
                .player_formation
        )
    );
    assert_eq!(
        world
            .resource::<crate::frontline::FrontLineToolState>()
            .selected_order(),
        Some(source)
    );
    assert!(world.resource::<CommandQueue>().is_empty());
}
fn route(world: &mut World) {
    world.resource_mut::<Probe>().frame += 1;
    assert!(
        world.resource::<Probe>().started.elapsed().as_secs() < 240,
        "objective native probe timed out"
    );
    let current = world.resource::<Probe>().stage;
    let bootstrap = match current {
        2 | 43 | 44 => Some("Inspect"),
        9 | 18 | 45 => Some("Objectives / status"),
        41 => Some("OOB"),
        19 => Some("Menu"),
        _ => None,
    };
    if let Some(label) = bootstrap
        && world.resource::<Probe>().hud_stage != Some(current)
    {
        assert!(
            crate::hud_probe::click_hud_button(world, label),
            "the rendered {label} control is available before stage {current}"
        );
        let mut probe = world.resource_mut::<Probe>();
        probe.hud_stage = Some(current);
        probe.stage_frame = probe.frame + 20;
        probe.trace.push_str(&format!("hud_stage={current}; rendered_tab={label}; production_handler=true; layout_wait_frames=20\n"));
    }
    if !prepare_toolbar_action(world, current) {
        return;
    }
    let simulation = world.resource::<SimulationResource>();
    let Some(context) = context(world) else {
        return;
    };
    let state = simulation.state();
    let tick = state.clock().elapsed().value();
    let objective = state.objective_for_source(context.player_source).cloned();
    let contact = state.combats().any(|combat| {
        (combat.target() == context.capture_target
            || (v3(world) && combat.target() == context.hold_target))
            && combat.status() == ech_sim::CombatStatus::Active
    });
    if tick != world.resource::<Probe>().last_tick {
        let line = format!("tick={tick} objective={objective:?} contact={contact}\n");
        let mut probe = world.resource_mut::<Probe>();
        probe.trace.push_str(&line);
        probe.last_tick = tick;
        probe.contact |= contact;
    }
    let probe = world.resource::<Probe>();
    let (current, elapsed) = (probe.stage, probe.frame.saturating_sub(probe.stage_frame));
    match current {
        0 => {
            assert_eq!(tick, 0);
            assert!(world.resource::<ClockControl>().is_paused());
            let state = world.resource::<SimulationResource>().state().clone();
            if v3(world) {
                assert_eq!(
                    state.control_at(context.capture_target),
                    Some(ech_sim::TerritorialControl::Controlled(
                        ech_sim::FactionId::SideB
                    ))
                );
            }
            fs::create_dir_all(&world.resource::<Probe>().directory).expect("evidence directory");
            world.resource_mut::<Probe>().baseline = Some(state);
            if v3(world) {
                let binding = world
                    .resource::<crate::session::V3PlayablePresentation>()
                    .0
                    .as_ref()
                    .expect("validated cached named target");
                let line = format!(
                    "scenario=italy-v3-playable; named_place={}; exact_target_global={}; exact_target={:?}; operational_capture_target={:?}; scenario_victory_and_operational_objectives_separate=true\n",
                    binding.place_id,
                    binding.target_global_id,
                    binding.target,
                    context.capture_target,
                );
                world.resource_mut::<Probe>().trace.push_str(&line);
            }
            stage(world, 1);
        }
        1 if elapsed >= 35 => {
            capture(world, "01-paused-frontline");
            stage(world, 2);
        }
        2 if elapsed >= 18 => {
            assert!(world.resource::<ObjectiveTool>().drawing);
            stage(world, 3);
        }
        3 if elapsed >= 18 => {
            assert!(
                world.resource::<ObjectiveTool>().preview.is_some(),
                "{:?}",
                world.resource::<ObjectiveTool>().error
            );
            assert_draft_target(world, context.player_source, context.hold_target);
            capture(world, "02-hold-preview");
            stage(world, 4);
        }
        4 if elapsed >= 18 => {
            assert!(objective.is_some(), "hold not admitted");
            stage(world, 5);
        }
        5 | 6 if elapsed >= 18 => stage(world, current + 1),
        7 => {
            if objective
                .as_ref()
                .is_some_and(|o| o.status == ech_sim::FrontLineObjectiveStatus::Secured)
            {
                capture(world, "03-hold-secured");
                stage(world, 8);
            } else {
                assert!(tick < 160, "hold did not secure: {objective:?}");
            }
        }
        8 if elapsed >= 18 => {
            assert!(world.resource::<ClockControl>().is_paused());
            stage(world, 9);
        }
        9 if elapsed >= 18 => {
            assert!(world.resource::<ObjectiveTool>().drawing);
            stage(world, 10);
        }
        10 if elapsed >= 18 => {
            assert!(world.resource::<ObjectiveTool>().drawing);
            assert_eq!(
                world.resource::<ObjectiveTool>().spec.mode,
                ech_sim::FrontLineObjectiveMode::CaptureAndHold
            );
            stage(world, 11);
        }
        11 if elapsed >= 18 => {
            assert!(
                world.resource::<ObjectiveTool>().preview.is_some(),
                "{:?}",
                world.resource::<ObjectiveTool>().error
            );
            assert_draft_target(world, context.player_source, context.capture_target);
            stage(world, 12);
        }
        12 if elapsed >= 15 => {
            capture(world, "04-capture-preview");
            stage(world, 13);
        }
        13 if elapsed >= 18 => {
            assert_eq!(
                objective.as_ref().unwrap().objective.mode,
                ech_sim::FrontLineObjectiveMode::CaptureAndHold
            );
            stage(world, 14);
        }
        14 if elapsed >= 18 => stage(world, 15),
        15 => {
            if objective.as_ref().is_some_and(|o| {
                o.phase == ech_sim::FrontLineObjectivePhase::Holding
                    && o.status == ech_sim::FrontLineObjectiveStatus::Secured
            }) {
                if let Some(started) = world.resource::<Probe>().captured_at {
                    if tick >= started + 20 {
                        world
                            .resource_mut::<Probe>()
                            .trace
                            .push_str("native_capture_held_for_20_ticks=true\n");
                        stage(world, 16);
                    }
                } else {
                    world.resource_mut::<Probe>().captured_at = Some(tick);
                    capture(world, "05-capture-and-hold");
                }
            } else {
                assert!(
                    world.resource::<Probe>().captured_at.is_none(),
                    "captured objective was not retained for the 20 tick observation: {objective:?}"
                );
                assert!(tick < 400, "capture did not secure: {objective:?}");
            }
        }
        16 if elapsed >= 18 => {
            assert!(world.resource::<ClockControl>().is_paused());
            stage(world, 17);
        }
        17 if elapsed >= 15 => {
            capture(world, "06-held-operation");
            if v3(world) {
                assert_eq!(
                    world
                        .resource::<SimulationResource>()
                        .state()
                        .control_at(context.capture_target),
                    Some(ech_sim::TerritorialControl::Controlled(
                        ech_sim::FactionId::SideA
                    ))
                );
                assert!(
                    objective
                        .as_ref()
                        .is_some_and(|objective| !objective.holders.is_empty())
                );
                world.resource_mut::<Probe>().trace.push_str(
                    "v3_existing_Hold_and_CaptureAndHold_controls=true; ordinary_capture_secured=true; capture_held_20_ticks=true\n",
                );
                stage(world, 18);
                return;
            }
            let state = world.resource::<SimulationResource>().state().clone();
            world.resource_mut::<Probe>().camera_baseline = Some(state);
            zoom(world, 24.0);
            stage(world, 30);
        }
        30..=32 if elapsed >= 25 => {
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world.resource::<Probe>().camera_baseline.as_ref().unwrap()
            );
            let expected = match current {
                30 => crate::overview::RepresentationLevel::Macro,
                31 => crate::overview::RepresentationLevel::Formations,
                _ => crate::overview::RepresentationLevel::Tactical,
            };
            assert_eq!(
                world.resource::<crate::overview::Overview>().level,
                expected
            );
            let entity = world
                .query_filtered::<Entity, With<super::ObjectiveMesh>>()
                .single(world)
                .expect("selected objective mesh");
            assert_ne!(world.get::<Visibility>(entity), Some(&Visibility::Hidden));
            let diameter = projected_hex_diameter(world);
            world.resource_mut::<Probe>().trace.push_str(&format!(
                "marker_zoom={expected:?}; projected_hex_logical_px={diameter:.3}; authoritative_state_unchanged=true\n"
            ));
            capture(world, &format!("06-zoom-{expected:?}"));
            if current < 32 {
                zoom(world, if current == 30 { 64.0 } else { 112.0 });
                stage(world, current + 1);
            } else {
                let unit = objective
                    .as_ref()
                    .unwrap()
                    .holders
                    .iter()
                    .copied()
                    .next()
                    .expect("physical captor");
                world.resource_mut::<Probe>().manual_unit = Some(unit);
                focus_unit(world, unit);
                stage(world, 33);
            }
        }
        33 if elapsed >= 25 => {
            let unit = world.resource::<Probe>().manual_unit.unwrap();
            let state = world.resource::<SimulationResource>().state();
            let position = state.unit(unit).unwrap().position();
            let mut candidates = position
                .checked_within_radius(3)
                .unwrap()
                .filter(|&cell| {
                    cell != position
                        && state
                            .map()
                            .get(cell)
                            .is_some_and(|tile| tile.is_traversable())
                        && state.control_at(cell)
                            == Some(ech_sim::TerritorialControl::Controlled(
                                ech_sim::FactionId::SideA,
                            ))
                        && state.occupants_at(cell).is_empty()
                })
                .collect::<Vec<_>>();
            candidates.sort_by_key(|&cell| (position.distance_to(cell), cell));
            let destination = candidates
                .into_iter()
                .find(|&cell| unblocked_map_target(world, cell))
                .expect("visible ordinary friendly manual destination");
            world.resource_mut::<Probe>().manual_destination = Some(destination);
            let next = if unit_group(world, unit).is_some() {
                34
            } else {
                36
            };
            stage(world, next);
        }
        34 if elapsed >= 18 => {
            let unit = world.resource::<Probe>().manual_unit.unwrap();
            let next =
                if access_point(world, crate::counter_access::AccessAction::Unit(unit)).is_some() {
                    36
                } else {
                    35
                };
            stage(world, next);
        }
        35 if elapsed >= 18 => stage(world, 36),
        36 if elapsed >= 18 => {
            let unit = world.resource::<Probe>().manual_unit.unwrap();
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .single_selected_unit(),
                Some(unit)
            );
            let next = if world
                .resource::<crate::counter_access::CounterAccess>()
                .open
                .is_some()
            {
                37
            } else {
                38
            };
            stage(world, next);
        }
        37 | 38 if elapsed >= 18 => stage(world, current + 1),
        39 if elapsed >= 18 => {
            let unit = world.resource::<Probe>().manual_unit.unwrap();
            let state = world.resource::<SimulationResource>().state();
            let order = state
                .order(unit)
                .expect("ordinary manual Move admitted")
                .clone();
            assert_eq!(order.source(), ech_sim::MovementPlanSource::Direct);
            assert!(order.status().is_active());
            assert!(
                state
                    .objective_for_source(context.player_source)
                    .unwrap()
                    .released
                    .contains(&unit)
            );
            world.resource_mut::<Probe>().manual_order = Some(order);
            world.resource_mut::<Probe>().trace.push_str(&format!("manual_supersession_unit={unit}; permanently_released=true; admitted_manual_move=true\n"));
            capture(world, "07-manual-supersession");
            focus_unit(world, ech_sim::UnitId::new(1090));
            stage(world, 40);
        }
        40 if elapsed >= 25 => {
            trace_hq_pick(world);
            stage(world, 41);
        }
        41 if elapsed >= 18 => {
            assert_eq!(
                world
                    .resource::<crate::operational_ui::FormationSelection>()
                    .selected(),
                Some(context.player_formation)
            );
            world.resource_mut::<Probe>().trace.push_str(
                "normal_oob_formation_selection=110; authoritative_selection_not_injected=true\n",
            );
            stage(world, 43);
        }
        43 | 44 if elapsed >= 18 => stage(world, current + 1),
        45 if elapsed >= 18 => {
            assert_eq!(
                objective.as_ref().unwrap().phase,
                ech_sim::FrontLineObjectivePhase::Cleared
            );
            let probe = world.resource::<Probe>();
            let state = world.resource::<SimulationResource>().state();
            assert_eq!(
                state.order(probe.manual_unit.unwrap()),
                probe.manual_order.as_ref()
            );
            world
                .resource_mut::<Probe>()
                .trace
                .push_str("cancellation_preserves_later_manual_order=true\n");
            capture(world, "07-cancelled");
            stage(world, 19);
        }
        18 if elapsed >= 18 => {
            assert_eq!(
                objective.as_ref().unwrap().phase,
                ech_sim::FrontLineObjectivePhase::Cleared
            );
            capture(world, "07-cancelled");
            stage(world, 19);
        }
        19 if elapsed >= 28 => stage(world, 20),
        20 if elapsed >= 30 => {
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world.resource::<Probe>().baseline.as_ref().unwrap()
            );
            assert!(world.resource::<ClockControl>().is_paused());
            assert!(world.resource::<CommandQueue>().is_empty());
            assert!(world.resource::<ObjectiveTool>().source.is_none());
            world.resource_mut::<Probe>().trace.push_str("restart_authoritative_equality=true; command_queue_empty=true; objective_ui_reset=true\n");
            capture(world, "08-restarted");
            stage(world, 21);
        }
        21 if elapsed >= 25 => {
            let probe = world.resource::<Probe>();
            if v3(world) {
                assert!(
                    probe.captured_at.is_some(),
                    "V3 must capture and retain a real hostile cell"
                );
            } else {
                assert!(
                    probe.contact,
                    "native capture must include ordinary combat contact"
                );
            }
            fs::write(probe.directory.join("native-trace.txt"), &probe.trace)
                .expect("native trace");
            eprintln!(
                "Project Echelon objective native PASS; contact={}; restarted=true",
                probe.contact
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
fn unit_group(
    world: &World,
    unit: ech_sim::UnitId,
) -> Option<crate::operational_ui::LocalInspection> {
    let cache = world.resource::<crate::units::micro_stacks::MicroStackCache>();
    world
        .resource::<crate::units::micro_stacks::MicroCounterRegions>()
        .stacks
        .iter()
        .find(|region| region.members > 1 && cache.members(region.filter).contains(&unit))
        .map(|region| crate::operational_ui::LocalInspection::Micro(region.filter))
}
fn access_point(world: &mut World, wanted: crate::counter_access::AccessAction) -> Option<Vec2> {
    if let crate::counter_access::AccessAction::Open(key) = wanted {
        return world
            .resource::<crate::selection::CounterOverlapState>()
            .published()
            .find(|(candidate, _)| *candidate == key)
            .map(|(_, rect)| rect.center());
    }
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    world
        .query::<(
            &crate::counter_access::AccessAction,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Node,
        )>()
        .iter(world)
        .find(|(action, node, _, inherited, layout)| {
            **action == wanted
                && node.size().min_element() > 0.
                && inherited.get()
                && layout.display != Display::None
        })
        .map(|(_, _, transform, _, _)| transform.affine().translation / scale)
}
fn unit_point(world: &mut World, unit: ech_sim::UnitId) -> Option<Vec2> {
    let counters = world
        .resource::<crate::units::micro_stacks::MicroCounterDiagnostics>()
        .counters
        .clone();
    let index = counters
        .iter()
        .position(|counter| counter.members.contains(&unit))?;
    let rect = counters[index].rect;
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    let blockers = world
        .query_filtered::<(
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
            &Node,
        ), (
            With<crate::ui_theme::UiPointerSurface>,
            Without<crate::units::CounterIdentityLabel>,
        )>()
        .iter(world)
        .filter(|(_, _, visibility, inherited, node)| {
            **visibility != Visibility::Hidden && inherited.get() && node.display != Display::None
        })
        .map(|(node, transform, _, _, _)| {
            Rect::from_center_size(transform.affine().translation / scale, node.size() / scale)
        })
        .collect::<Vec<_>>();
    [
        rect.center(),
        rect.min + Vec2::splat(2.),
        rect.max - Vec2::splat(2.),
        Vec2::new(rect.min.x + 2., rect.max.y - 2.),
        Vec2::new(rect.max.x - 2., rect.min.y + 2.),
    ]
    .into_iter()
    .find(|point| {
        !blockers.iter().any(|blocker| blocker.contains(*point))
            && !counters.iter().enumerate().any(|(other_index, other)| {
                other_index != index
                    && (other.headquarters.is_some(), other_index)
                        > (counters[index].headquarters.is_some(), index)
                    && other.rect.contains(*point)
            })
    })
}
fn focus_unit(world: &mut World, unit: ech_sim::UnitId) {
    let coordinate = world
        .resource::<SimulationResource>()
        .state()
        .unit(unit)
        .expect("physical unit")
        .position();
    let position =
        crate::offensive::world_cell(world.resource::<SimulationResource>().state(), coordinate)
            .expect("loaded physical cell");
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(position);
}
fn trace_hq_pick(world: &mut World) {
    let unit = ech_sim::UnitId::new(1090);
    let hit = unit_point(world, unit);
    let diagnostics = world.resource::<crate::units::micro_stacks::MicroCounterDiagnostics>();
    let eligible = diagnostics.eligible.contains(&unit);
    let published = diagnostics.published.contains(&unit);
    let offscreen = diagnostics.offscreen.contains(&unit);
    let rect = diagnostics
        .counters
        .iter()
        .find(|counter| counter.members.contains(&unit))
        .map(|counter| counter.rect);
    let scale = world
        .query::<&Window>()
        .single(world)
        .unwrap()
        .scale_factor()
        * world.resource::<UiScale>().0;
    let overlapping_surfaces = world
        .query_filtered::<(
            Option<&Name>,
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
            &Node,
        ), (
            With<crate::ui_theme::UiPointerSurface>,
            Without<crate::units::CounterIdentityLabel>,
        )>()
        .iter(world)
        .filter(|(_, _, _, visible, inherited, layout)| {
            **visible != Visibility::Hidden && inherited.get() && layout.display != Display::None
        })
        .filter_map(|(name, node, transform, _, _, _)| {
            let surface =
                Rect::from_center_size(transform.affine().translation / scale, node.size() / scale);
            rect.filter(|rect| {
                rect.min.cmplt(surface.max).all() && rect.max.cmpgt(surface.min).all()
            })
            .map(|_| {
                (
                    name.map_or("UiPointerSurface", Name::as_str).to_owned(),
                    surface,
                )
            })
        })
        .collect::<Vec<_>>();
    world.resource_mut::<Probe>().trace.push_str(&format!(
        "optional_hq_pick_diagnostic: unit={unit}; eligible={eligible}; published={published}; offscreen={offscreen}; rect={rect:?}; usable_helper_point={hit:?}; overlapping_visible_ui={overlapping_surfaces:?}; normal_OOB_row_used=true\n"
    ));
}
/// A framework map gesture must hit actual terrain, outside visible UI faces.
fn unblocked_map_target(world: &mut World, coordinate: ech_core::MicroHexCoord) -> bool {
    let position =
        crate::offensive::world_cell(world.resource::<SimulationResource>().state(), coordinate)
            .expect("loaded candidate");
    let point = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .ok()
        .and_then(|(camera, transform)| camera.world_to_viewport(transform, position).ok());
    let Some(point) = point else {
        return false;
    };
    let window = world
        .query::<&Window>()
        .single(world)
        .expect("primary window");
    if point.x < 0. || point.y < 0. || point.x >= window.width() || point.y >= window.height() {
        return false;
    }
    let physical_point = point * window.scale_factor();
    !world
        .query_filtered::<(
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
            &Node,
            Option<&bevy::ui::CalculatedClip>,
        ), With<crate::ui_theme::UiPointerSurface>>()
        .iter(world)
        .any(|(node, transform, visible, inherited, layout, clip)| {
            *visible != Visibility::Hidden
                && inherited.get()
                && layout.display != Display::None
                && crate::ui_theme::ui_node_contains_point(node, transform, clip, physical_point)
        })
}
/// Passive view measurement used by the existing Auto representation policy.
fn projected_hex_diameter(world: &mut World) -> f32 {
    let scale = world.resource::<UiScale>().0;
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .expect("operational camera");
    let anchor = transform.translation() + transform.forward() * 10.0;
    let origin = camera
        .world_to_viewport(transform, anchor)
        .expect("projected camera-relative anchor");
    let diameter = [Vec3::X, Vec3::Z]
        .into_iter()
        .map(|axis| {
            camera
                .world_to_viewport(transform, anchor + axis * crate::map_layout::HEX_SIDE * 2.0)
                .expect("projected microhex diameter")
                .distance(origin)
        })
        .fold(0.0_f32, f32::max)
        / scale;
    assert!(diameter.is_finite() && diameter > 0.0);
    diameter
}
fn zoom(world: &mut World, target_diameter: f32) {
    let measured = projected_hex_diameter(world);
    let mut new_scale = None;
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale *= measured / target_diameter;
            new_scale = Some(projection.scale);
        }
    }
    let new_scale = new_scale.expect("orthographic camera pose");
    assert!(new_scale.is_finite() && new_scale > 0.0);
    world.resource_mut::<Probe>().trace.push_str(&format!(
        "camera_pose_projected_before_logical_px={measured:.3}; target_logical_px={target_diameter:.3}; scale={new_scale:.6}\n"
    ));
}

fn capture(world: &mut World, name: &str) {
    let probe = world.resource::<Probe>();
    fs::write(probe.directory.join("native-trace.txt"), &probe.trace).expect("trace checkpoint");
    let path = probe.directory.join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("screenshot format")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("native screenshot");
        });
}
