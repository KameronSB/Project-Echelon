//! Opt-in native command-input verification. Framework press/hold/release
//! reaches ordinary picking, UI focus, adapters and authoritative admission.
//! This does not establish manual desktop/OS pointer testing.
use std::{collections::BTreeSet, fs, path::PathBuf, time::Instant};

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::{CommandResult, FactionId, FormationId, GameState, UnitId, UnitRole};

use crate::{
    operational_ui::FormationSelection,
    selection::MapSelection,
    session::SessionAppExt,
    simulation::{CommandOutcome, CommandQueue, SimulationResource},
    toolbar::ToolbarAction,
    units::micro_stacks::MicroCounterDiagnostics,
};

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Unit(UnitId, bool),
    Formation(FormationId, bool),
    Button(ToolbarAction),
    GuardedRight(UnitId),
}

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    normal_sources: bool,
    record_clips: bool,
    frame: u32,
    step: usize,
    phase: u32,
    started: Instant,
    previous: Instant,
    last_click: Instant,
    interval_ns: u128,
    pointer: Option<Vec2>,
    toolbar_scroll: Option<(Vec2, f32)>,
    toolbar_wait_frame: u32,
    toolbar_attempts: u8,
    baseline: Option<GameState>,
    hqs: [UnitId; 4],
    battalion: UnitId,
    corps: Option<FormationId>,
    army: Option<FormationId>,
    created_corps: Option<FormationId>,
    corps_hq: Option<UnitId>,
    army_hq: Option<UnitId>,
    oob_source: Option<FormationId>,
    running_admission: bool,
    running_start_tick: u64,
    running_started: Option<Instant>,
    assertions: usize,
    csv: String,
    checks: String,
    view_sweep: Option<ViewSweep>,
    clock_frames: u32,
    clock_start_tick: u64,
    clock_original_speed: crate::clock::SpeedLevel,
    clock_selection: Option<(BTreeSet<UnitId>, Vec<FormationId>)>,
}

struct ViewSweep {
    phase: u32,
    units: BTreeSet<UnitId>,
    formations: Vec<FormationId>,
    macro_generation: u64,
    macro_source_visits: u64,
    micro_generation: u64,
}

#[derive(Component)]
struct ProbeCaption;

pub(super) fn install(app: &mut App, directory: PathBuf) {
    let now = Instant::now();
    app.insert_resource(Probe {
        directory, frame: 0, step: 0, phase: 0,
        normal_sources: std::env::var_os("ECH_COMMAND_INPUT_NORMAL_SOURCES").is_some(),
        record_clips: std::env::var_os("ECH_COMMAND_INPUT_CLIPS").is_some(),
        started: now, previous: now, last_click: now,
        interval_ns: 0, pointer: None, baseline: None,
        toolbar_scroll: None, toolbar_wait_frame: 0, toolbar_attempts: 0,
        hqs: [UnitId::new(0); 4], battalion: UnitId::new(1001),
        corps: None, army: None, created_corps: None, corps_hq: None, army_hq: None,
        oob_source: None, running_admission: false, running_start_tick: 0, running_started: None,
        assertions: 0,
        view_sweep: None, clock_frames: 0, clock_start_tick: 0,
        clock_original_speed: crate::clock::SpeedLevel::One, clock_selection: None,
        csv: "frame,step,phase,inter_frame_ns,schedule_wall_ns,selected_units,selected_formations,physical_units,physical_hqs,macro_generation,tick\n".into(),
        checks: "Project Echelon native command input assertions\nInput provenance: framework ButtonInput and Window cursor through production dispatch; no manual OS gestures.\n".into(),
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, begin)
    .add_session_systems(Last, route)
    .add_systems(PreUpdate, framework_input
        .after(bevy::input::InputSystems)
        .before(bevy::ui::UiSystems::Focus)
        .before(crate::ui_theme::route_ui_input));
}

fn begin(world: &mut World) {
    {
        let now = Instant::now();
        let mut probe = world.resource_mut::<Probe>();
        probe.frame += 1;
        probe.interval_ns = now.duration_since(probe.previous).as_nanos();
        probe.previous = now;
        probe.started = now;
    }
    if world.resource::<Probe>().frame == 1 {
        initialize(world);
    }
}

fn fixture(original: &GameState, stacked: bool) -> GameState {
    let first = original
        .unit(UnitId::new(1090))
        .expect("fixture HQ")
        .position();
    let coordinate = original
        .map()
        .iter()
        .map(|tile| tile.coordinate())
        .find(|&coordinate| {
            original
                .map()
                .get(coordinate)
                .is_some_and(|tile| tile.is_traversable())
                && original.control_at(coordinate)
                    == Some(ech_sim::TerritorialControl::Controlled(FactionId::SideA))
                && original.occupants_at(coordinate).is_empty()
                && coordinate.distance_to(first) <= 3
        })
        .expect("friendly empty fixture cell near first HQ");
    let mut state = GameState::new(original.map().clone());
    for (cell, control) in original.control() {
        state.set_control(cell, control).expect("fixture control");
    }
    for unit in original.units() {
        let position = if stacked && [1090, 1190, 1490, 1001].contains(&unit.id().value()) {
            coordinate
        } else {
            unit.position()
        };
        state
            .insert_unit(ech_sim::Unit::new_with_role(
                unit.id(),
                unit.faction(),
                unit.technical_label(),
                position,
                unit.movement_profile(),
                unit.role(),
            ))
            .expect("bounded fixture occupancy");
    }
    state
        .install_order_of_battle(original.oob().definition().clone())
        .expect("fixture OOB");
    state
}

fn initialize(world: &mut World) {
    let directory = world.resource::<Probe>().directory.clone();
    fs::create_dir_all(directory).expect("command input evidence directory");
    let fixture_kind = std::env::var("ECH_COMMAND_INPUT_FIXTURE").ok();
    assert!(
        fixture_kind.is_none() || !world.resource::<Probe>().normal_sources,
        "normal scenario verification must retain the original authoritative state"
    );
    if let Some(kind) = &fixture_kind {
        assert!(
            matches!(kind.as_str(), "clean" | "stack"),
            "fixture is clean or stack"
        );
        let state = fixture(
            world.resource::<SimulationResource>().state(),
            kind == "stack",
        );
        world.insert_resource(SimulationResource::new(state));
        world.insert_resource(crate::macro_units::MacroUnitCache::default());
        world.insert_resource(crate::units::micro_stacks::MicroStackCache::default());
    }
    let state = world.resource::<SimulationResource>().state().clone();
    // Italy's first Division starts with a defensive operation. Exercise free
    // independent commands without stripping that scenario responsibility.
    let source_ids = if world.resource::<Probe>().normal_sources {
        [112, 115, 130, 140]
    } else {
        [110, 112, 130, 115]
    };
    let hqs = source_ids.map(|id| {
        state
            .oob()
            .formation(FormationId::new(id))
            .and_then(ech_sim::FormationRecord::hq_unit)
            .expect("native hierarchy source HQ")
    });
    {
        let mut probe = world.resource_mut::<Probe>();
        probe.hqs = hqs;
        probe.oob_source = Some(FormationId::new(source_ids[3]));
        probe.baseline = Some(state);
        probe
            .checks
            .push_str(&format!("Fixture: {fixture_kind:?}; sources: {hqs:?}\n"));
    }
    let mut clock = world.resource_mut::<crate::clock::ClockControl>();
    if !clock.is_paused() {
        crate::clock::apply_clock_button(&mut clock, crate::clock::ClockButtonAction::PauseToggle);
    }
    world
        .resource_mut::<crate::overview::Overview>()
        .force_micro();
    world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set_scale_factor_override(Some(1.));
        window.resolution.set(1920., 1080.);
    }
    world
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale = 1.;
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = 0.48;
        }
    }
    focus_unit(world, hqs[0]);
    world.spawn((
        ProbeCaption,
        Text::new("Project Echelon: framework command-input capture"),
        TextFont {
            font_size: FontSize::Px(17.),
            ..default()
        },
        TextColor(Color::WHITE),
        Node {
            position_type: PositionType::Absolute,
            top: px(12.),
            left: px(410.),
            padding: UiRect::all(px(8.)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.02, 0.025, 0.04, 0.92)),
        GlobalZIndex(100),
        bevy::ui::FocusPolicy::Pass,
    ));
}

fn gesture(probe: &Probe) -> Option<Gesture> {
    Some(match probe.step {
        0 => Gesture::Unit(probe.hqs[0], false),
        1 => Gesture::Unit(probe.hqs[1], true),
        2 => Gesture::Unit(probe.hqs[2], true),
        3 | 4 => Gesture::Unit(probe.hqs[1], true),
        5 => Gesture::Button(ToolbarAction::CreateCorps),
        6 => Gesture::Unit(probe.corps_hq?, false),
        7 => Gesture::Formation(probe.oob_source?, true),
        8 => Gesture::Button(ToolbarAction::CreateCorps),
        9 => Gesture::Button(ToolbarAction::FormArmy),
        10 => Gesture::Unit(probe.hqs[0], false),
        11 => Gesture::Unit(probe.battalion, true),
        12 => Gesture::Button(ToolbarAction::CreateCorps),
        13 => Gesture::Button(ToolbarAction::FormArmy),
        14 => Gesture::Unit(probe.hqs[2], false),
        15 => Gesture::GuardedRight(probe.army_hq?),
        _ => return None,
    })
}

pub(crate) fn focus_unit(world: &mut World, id: UnitId) {
    let state = world.resource::<SimulationResource>().state();
    let unit = state.unit(id).expect("native pointer target");
    let coordinate = unit.position();
    let center = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = crate::terrain::elevation_to_world_height(
        state
            .map()
            .get(coordinate)
            .expect("target terrain")
            .elevation(),
    );
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(Vec3::new(center.x, height, center.y));
}

fn button_point(world: &mut World, action: ToolbarAction) -> Option<Vec2> {
    // The shelf has the same captions. Resolve the actual toolbar control,
    // including visible disabled controls for negative admission tests.
    let entity = world
        .query::<(Entity, &ToolbarAction)>()
        .iter(world)
        .find_map(|(entity, candidate)| (*candidate == action).then_some(entity))?;
    if !crate::hud_probe::rendered_geometry(world, entity) {
        return None;
    }
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    Some(world.get::<UiGlobalTransform>(entity)?.affine().translation / scale)
}

fn hierarchy_button_label(action: ToolbarAction) -> &'static str {
    match action {
        ToolbarAction::CreateCorps => "Create Corps",
        ToolbarAction::FormArmy => "Form Army",
        _ => unreachable!("hierarchy probe only requests its two command controls"),
    }
}

/// Follow the normal HUD tabs and wheel routing before the original pointer
/// gesture. This preparation never changes selection or authoritative state.
fn prepare_hierarchy_button(world: &mut World, action: ToolbarAction) -> bool {
    let frame = world.resource::<Probe>().frame;
    if frame < world.resource::<Probe>().toolbar_wait_frame {
        return false;
    }
    if !world
        .resource::<crate::hud::HudLayout>()
        .visible(crate::hud::HudPanel::Toolbar)
    {
        assert!(crate::hud_probe::click_hud_button(world, "Inspect"));
        let mut probe = world.resource_mut::<Probe>();
        probe.toolbar_attempts += 1;
        assert!(probe.toolbar_attempts <= 8, "bounded HUD tab preparation");
        probe.toolbar_wait_frame = frame + 20;
        return false;
    }
    if button_point(world, action).is_some() {
        return true;
    }
    let rect = world
        .resource::<crate::hud::HudLayout>()
        .rect(crate::hud::HudPanel::Toolbar)
        .expect("visible toolbar geometry");
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("one evidence window")
        .scale_factor()
        * world.resource::<UiScale>().0;
    let target_y = world
        .query::<(&ToolbarAction, &UiGlobalTransform)>()
        .iter(world)
        .find_map(|(candidate, transform)| {
            (*candidate == action).then_some(transform.affine().translation.y / scale)
        })
        .expect("retained hierarchy control");
    let direction = ((rect.center().y - target_y) / 28.).clamp(-2., 2.);
    let mut probe = world.resource_mut::<Probe>();
    probe.toolbar_attempts += 1;
    assert!(
        probe.toolbar_attempts <= 8,
        "bounded wheel preparation for {}",
        hierarchy_button_label(action)
    );
    probe.toolbar_scroll = Some((rect.center(), direction));
    probe.toolbar_wait_frame = frame + 20;
    false
}

pub(crate) fn unit_point(world: &mut World, id: UnitId) -> Option<Vec2> {
    let counters = world.resource::<MicroCounterDiagnostics>().counters.clone();
    let target = counters
        .iter()
        .position(|counter| counter.members.contains(&id))?;
    let rect = counters[target].rect;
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
        .filter(|(_, _, visible, inherited, node)| {
            **visible != Visibility::Hidden && inherited.get() && node.display != Display::None
        })
        .map(|(node, transform, _, _, _)| {
            Rect::from_center_size(transform.affine().translation / scale, node.size() / scale)
        })
        .collect::<Vec<_>>();
    let is_hq = counters[target].headquarters.is_some();
    [
        rect.center(),
        rect.min + Vec2::splat(2.),
        rect.max - Vec2::splat(2.),
        Vec2::new(rect.min.x + 2., rect.max.y - 2.),
        Vec2::new(rect.max.x - 2., rect.min.y + 2.),
    ]
    .into_iter()
    .find(|point| {
        !blockers.iter().any(|r| r.contains(*point))
            && !counters.iter().enumerate().any(|(index, other)| {
                index != target
                    && (other.headquarters.is_some(), index) > (is_hq, target)
                    && other.rect.contains(*point)
            })
    })
}

pub(crate) fn unit_group(
    world: &World,
    id: UnitId,
) -> Option<crate::operational_ui::LocalInspection> {
    let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
    world
        .resource::<crate::units::micro_stacks::MicroCounterRegions>()
        .stacks
        .iter()
        .find(|region| region.members > 1 && micro.members(region.filter).contains(&id))
        .map(|region| crate::operational_ui::LocalInspection::Micro(region.filter))
}

pub(crate) fn access_point(
    world: &mut World,
    wanted: crate::counter_access::AccessAction,
) -> Option<Vec2> {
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

fn framework_input(world: &mut World) {
    use crate::counter_access::AccessAction;
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    if let Some((point, delta)) = world.resource_mut::<Probe>().toolbar_scroll.take() {
        let scale = world.resource::<UiScale>().0;
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window
                .bypass_change_detection()
                .set_cursor_position(Some(point * scale));
        }
        world
            .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
            .delta = Vec2::new(0., delta);
        return;
    }
    if world.resource::<Probe>().step >= 16 {
        clock_pointer(world);
        return;
    }
    let probe = world.resource::<Probe>();
    let phase = probe.phase;
    let gesture = gesture(probe);
    let target = match gesture {
        Some(Gesture::Unit(id, _)) => Some(id),
        _ => None,
    };
    let group = target.and_then(|id| unit_group(world, id));
    let clock_segment = world.resource::<Probe>().step == 9 && matches!(phase, 27..=29 | 37..=39);
    let segment = match phase {
        27..=29 if clock_segment => Some((27, 29)),
        37..=39 if clock_segment => Some((37, 39)),
        11..=13 if group.is_some() => Some((11, 13)),
        17..=19 if group.is_some() => Some((17, 19)),
        31..=33 if gesture.is_some() => Some((31, 33)),
        37..=39 if target.is_some() => Some((37, 39)),
        _ => None,
    };
    let (press, release) = segment.unwrap_or((0, 0));
    if phase == press && segment.is_some() {
        let point = match press {
            27 | 37 if clock_segment => {
                clock_button_point(world, crate::clock::ClockButtonAction::PauseToggle)
            }
            11 => group.and_then(|key| access_point(world, AccessAction::Open(key))),
            17 => {
                if target
                    .and_then(|id| access_point(world, AccessAction::Unit(id)))
                    .is_some()
                {
                    None
                } else {
                    group.and_then(|key| access_point(world, AccessAction::Group(key)))
                }
            }
            31 => Some(
                match gesture.expect("gesture ready") {
                    Gesture::Unit(id, _) => {
                        if group.is_some() {
                            access_point(world, AccessAction::Unit(id))
                        } else {
                            unit_point(world, id)
                        }
                    }
                    Gesture::GuardedRight(id) => unit_point(world, id),
                    Gesture::Formation(id, _) => {
                        crate::oob_panel::probe_formation_row_point(world, id)
                    }
                    Gesture::Button(action) => button_point(world, action),
                }
                .unwrap_or_else(|| panic!("No exposed hit point for {gesture:?} in {group:?}")),
            ),
            37 => access_point(world, AccessAction::Close),
            _ => None,
        };
        world.resource_mut::<Probe>().pointer = point;
    }
    let point = if segment.is_some() {
        world.resource::<Probe>().pointer
    } else {
        None
    };
    let active = point.is_some() && segment.is_some();
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        // Match the other native input probes when the runner starts in the background.
        if active && !window.focused {
            eprintln!("Project Echelon stack probe supplies focus for the pointer gesture");
            window.bypass_change_detection().focused = true;
        }
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|p| p * scale));
    }
    if active {
        let gesture = gesture.expect("active gesture");
        if press == 31
            && matches!(
                gesture,
                Gesture::Unit(_, true) | Gesture::Formation(_, true) | Gesture::GuardedRight(_)
            )
        {
            world
                .resource_mut::<ButtonInput<KeyCode>>()
                .press(KeyCode::ControlLeft);
        }
        let button = if press == 31 && matches!(gesture, Gesture::GuardedRight(_)) {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(button);
        if phase > press {
            mouse.clear();
        }
        if phase == release {
            mouse.release(button);
        }
    }
}

fn selected(world: &World) -> BTreeSet<UnitId> {
    world.resource::<MapSelection>().units().iter().collect()
}

fn hqs(state: &GameState) -> BTreeSet<UnitId> {
    state
        .units()
        .filter(|unit| unit.role() == UnitRole::Headquarters)
        .map(ech_sim::Unit::id)
        .collect()
}

fn children(state: &GameState, parent: FormationId) -> BTreeSet<FormationId> {
    state
        .oob()
        .effective_children(parent, state.clock().elapsed())
        .iter()
        .map(|record| record.id())
        .collect()
}

/// Ordinary defensive work may progress elsewhere while the clock runs. The
/// four explicit hierarchy sources and their physical HQs must remain intact
/// and acquire no incidental tactical movement from this input route.
fn assert_hierarchy_sources_unchanged(
    before: &GameState,
    after: &GameState,
    source_hqs: [UnitId; 4],
    corps_hq: Option<UnitId>,
) {
    let mut units = source_hqs.into_iter().collect::<BTreeSet<_>>();
    units.extend(corps_hq);
    for hq in source_hqs {
        let formation = before
            .oob()
            .hq_formation_for_unit(hq)
            .expect("source HQ identity")
            .id();
        assert_eq!(
            after.oob().hq_formation_for_unit(hq).map(|f| f.id()),
            Some(formation)
        );
        let original = before.effective_operational_manoeuvre_battalion_ids(formation);
        assert_eq!(
            after.effective_operational_manoeuvre_battalion_ids(formation),
            original
        );
        units.extend(original);
    }
    for id in units {
        assert_eq!(
            after.unit(id),
            before.unit(id),
            "hierarchy source {id} retains its physical state"
        );
        assert_eq!(
            after.order(id),
            before.order(id),
            "hierarchy source {id} receives no accidental Move"
        );
        assert_eq!(
            after.destination_intent(id),
            before.destination_intent(id),
            "hierarchy source {id} retains destination authority"
        );
    }
}

fn verify(world: &mut World) {
    let step = world.resource::<Probe>().step;
    let before = world
        .resource::<Probe>()
        .baseline
        .as_ref()
        .expect("baseline")
        .clone();
    let after = world.resource::<SimulationResource>().state().clone();
    let source_hqs = world.resource::<Probe>().hqs;
    let expect_units = match step {
        0 => Some(vec![source_hqs[0]]),
        1 => Some(vec![source_hqs[0], source_hqs[1]]),
        2 | 4 => Some(source_hqs[..3].to_vec()),
        3 => Some(vec![source_hqs[0], source_hqs[2]]),
        6 => Some(vec![world.resource::<Probe>().corps_hq.expect("Corps HQ")]),
        7 => Some(vec![world.resource::<Probe>().corps_hq.expect("Corps HQ")]),
        10 => Some(vec![source_hqs[0]]),
        11 => Some(vec![source_hqs[0], world.resource::<Probe>().battalion]),
        14 | 15 => Some(vec![source_hqs[2]]),
        _ => None,
    };
    if let Some(expected) = expect_units {
        assert_eq!(
            selected(world),
            expected.into_iter().collect(),
            "exact physical selection at step {step}"
        );
    }
    match step {
        5 => {
            let Some(CommandResult::CorpsCreation(ech_sim::CorpsCreationResult::Created {
                corps_id,
                headquarters_unit,
                direct_subordinates,
                ..
            })) = world.resource::<CommandOutcome>().result.clone()
            else {
                panic!(
                    "native Create Corps must admit: {:?}; use ECH_COMMAND_INPUT_FIXTURE=clean for an isolated structural fixture",
                    world.resource::<CommandOutcome>()
                );
            };
            let expected = source_hqs[..3]
                .iter()
                .map(|&id| before.oob().hq_formation_for_unit(id).unwrap().id())
                .collect::<BTreeSet<_>>();
            assert_eq!(
                direct_subordinates.into_iter().collect::<BTreeSet<_>>(),
                expected
            );
            assert_eq!(children(&after, corps_id), expected);
            assert_eq!(
                hqs(&after)
                    .difference(&hqs(&before))
                    .copied()
                    .collect::<Vec<_>>(),
                [headquarters_unit]
            );
            assert_eq!(after.units().len(), before.units().len() + 1);
            for id in expected {
                assert_eq!(
                    after.oob().formation(id).unwrap().administrative_parent(),
                    before.oob().formation(id).unwrap().administrative_parent()
                );
            }
            for unit in before.units() {
                assert_eq!(after.unit(unit.id()), Some(unit));
            }
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(corps_id)
            );
            let mut probe = world.resource_mut::<Probe>();
            probe.corps = Some(corps_id);
            probe.corps_hq = Some(headquarters_unit);
            probe.baseline = Some(after.clone());
        }
        9 => {
            assert!(
                world.resource::<Probe>().running_admission,
                "Form Army reached the normal boundary while running"
            );
            assert!(
                before.clock().elapsed().value() > world.resource::<Probe>().running_start_tick,
                "a real authoritative tick precedes Army admission"
            );
            let Some(CommandResult::ArmyFormation(ech_sim::ArmyFormationResult::Created {
                army,
                corps,
                created_corps,
            })) = world.resource::<CommandOutcome>().result.clone()
            else {
                panic!(
                    "native Form Army must admit: {:?}",
                    world.resource::<CommandOutcome>()
                );
            };
            let existing = world.resource::<Probe>().corps.expect("existing Corps");
            assert_eq!(created_corps.len(), 1);
            assert_eq!(
                corps.into_iter().collect::<BTreeSet<_>>(),
                [existing, created_corps[0]].into_iter().collect()
            );
            assert_eq!(
                children(&after, army),
                [existing, created_corps[0]].into_iter().collect()
            );
            assert_eq!(
                children(&after, created_corps[0]),
                [before
                    .oob()
                    .hq_formation_for_unit(source_hqs[3])
                    .unwrap()
                    .id()]
                .into_iter()
                .collect()
            );
            assert_eq!(
                after.oob().formation(existing),
                before.oob().formation(existing)
            );
            assert_eq!(children(&after, existing), children(&before, existing));
            assert_hierarchy_sources_unchanged(
                &before,
                &after,
                source_hqs,
                world.resource::<Probe>().corps_hq,
            );
            for unit in before.units() {
                assert!(
                    after.unit(unit.id()).is_some(),
                    "existing UnitId is retained"
                );
            }
            let expected_battalions = before
                .effective_operational_manoeuvre_battalion_ids(existing)
                .into_iter()
                .chain(
                    before.effective_operational_manoeuvre_battalion_ids(
                        before
                            .oob()
                            .hq_formation_for_unit(source_hqs[3])
                            .unwrap()
                            .id(),
                    ),
                )
                .collect::<BTreeSet<_>>();
            let actual_battalions = after.effective_operational_manoeuvre_battalion_ids(army);
            assert_eq!(actual_battalions.len(), expected_battalions.len());
            assert_eq!(
                actual_battalions.into_iter().collect::<BTreeSet<_>>(),
                expected_battalions
            );
            let army_hq = after.oob().formation(army).unwrap().hq_unit().unwrap();
            let new_corps_hq = after
                .oob()
                .formation(created_corps[0])
                .unwrap()
                .hq_unit()
                .unwrap();
            assert_eq!(
                hqs(&after)
                    .difference(&hqs(&before))
                    .copied()
                    .collect::<BTreeSet<_>>(),
                [army_hq, new_corps_hq].into_iter().collect()
            );
            assert_eq!(after.units().len(), before.units().len() + 2);
            assert_eq!(
                world.resource::<FormationSelection>().selected(),
                Some(army)
            );
            let mut probe = world.resource_mut::<Probe>();
            probe.army = Some(army);
            probe.army_hq = Some(army_hq);
            probe.created_corps = Some(created_corps[0]);
            probe.baseline = Some(after.clone());
        }
        8 | 12 | 13 => {
            assert_eq!(
                after, before,
                "disabled hierarchy button changes no authoritative state"
            );
            let feedback = world
                .resource::<crate::selection::ContextualOrderFeedback>()
                .message();
            assert!(
                feedback.contains(if step == 8 {
                    "cannot be a source"
                } else {
                    "Battalion"
                }),
                "{feedback}"
            );
        }
        15 => {
            assert_eq!(
                after, before,
                "Ctrl-right hierarchy guard must never issue movement or attack"
            );
            assert!(
                world
                    .resource::<crate::selection::ContextualOrderFeedback>()
                    .message()
                    .contains("Select whole formations")
            );
        }
        _ => assert_eq!(
            after, before,
            "selection gesture changes no authoritative state"
        ),
    }
    if step == 9 {
        assert!(after.clock().elapsed() >= before.clock().elapsed());
    } else {
        assert_eq!(after.clock(), before.clock());
    }
    assert!(world.resource::<CommandQueue>().is_empty());
    let expected = after
        .units()
        .filter(|unit| unit.is_on_map() && after.occupants_at(unit.position()).contains(&unit.id()))
        .map(ech_sim::Unit::id)
        .collect::<BTreeSet<_>>();
    let diagnostic = world.resource::<MicroCounterDiagnostics>();
    assert_eq!(
        diagnostic.cached, expected,
        "cached exact current physical UnitIds"
    );
    assert_eq!(
        diagnostic.eligible, expected,
        "all active tactical UnitIds eligible"
    );
    assert!(diagnostic.published.is_disjoint(&diagnostic.offscreen));
    assert_eq!(
        diagnostic
            .published
            .union(&diagnostic.offscreen)
            .copied()
            .collect::<BTreeSet<_>>(),
        expected
    );
    let represented = diagnostic
        .counters
        .iter()
        .flat_map(|counter| counter.members.iter().copied())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        represented, diagnostic.published,
        "every published face reconciles to exact UnitIds"
    );
    let membership = format!(
        "Membership step {step}: cached={:?}; published={:?}; offscreen={:?}\n",
        diagnostic.cached, diagnostic.published, diagnostic.offscreen
    );
    let ids = selected(world);
    let formations = world
        .resource::<FormationSelection>()
        .iter()
        .collect::<Vec<_>>();
    let completed_gesture = gesture(world.resource::<Probe>());
    let mut probe = world.resource_mut::<Probe>();
    probe.assertions += 1;
    probe.checks.push_str(&format!("PASS step {step}: {completed_gesture:?}; physical selection={ids:?}; formations={formations:?}; units={}; HQs={}\n", after.units().len(), hqs(&after).len()));
    probe.checks.push_str(&membership);
}

fn capture(world: &mut World, name: &str) {
    // Full frame sequences are opt-in; routine validation retains only useful
    // checkpoints and writes to the caller's local capture directory.
    if name.starts_with("clip-") && !world.resource::<Probe>().record_clips {
        return;
    }
    let path = world
        .resource::<Probe>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let rgb = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("native capture image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", rgb.width(), rgb.height()).into_bytes();
            bytes.extend_from_slice(rgb.as_raw());
            fs::write(&path, bytes).expect("write native command frame");
        });
}

fn checkpoint(world: &World) {
    let probe = world.resource::<Probe>();
    fs::write(probe.directory.join("frame-times.csv"), &probe.csv).expect("write native timings");
    fs::write(probe.directory.join("assertions.txt"), &probe.checks)
        .expect("write native assertions");
}

fn caption(world: &mut World, label: String) {
    for mut text in world
        .query_filtered::<&mut Text, With<ProbeCaption>>()
        .iter_mut(world)
    {
        text.0 = label.clone();
    }
}

pub(crate) fn zoom(world: &mut World, scale: f32) {
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = scale;
        }
    }
}

fn resize(world: &mut World, size: Vec2, scale: f32) {
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set(size.x, size.y);
    }
    world
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale = scale;
}

fn view_sweep(world: &mut World) {
    use crate::overview::{Overview, RepresentationLevel, ViewOverride};
    let sweep = world
        .resource::<Probe>()
        .view_sweep
        .as_ref()
        .expect("view sweep");
    let phase = sweep.phase;
    assert_eq!(selected(world), sweep.units);
    assert_eq!(
        world
            .resource::<FormationSelection>()
            .iter()
            .collect::<Vec<_>>(),
        sweep.formations
    );
    assert_eq!(
        world.resource::<SimulationResource>().state(),
        world.resource::<Probe>().baseline.as_ref().unwrap()
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    let macros = world.resource::<crate::macro_units::MacroUnitCache>();
    assert_eq!(macros.generation, sweep.macro_generation);
    assert_eq!(macros.source_visits, sweep.macro_source_visits);
    let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
    assert_eq!(micro.content_generation, sweep.micro_generation);
    assert_eq!(
        micro.last_source_visits, 0,
        "camera and resize visit no source units"
    );
    match phase {
        0 => {
            world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
            zoom(world, 0.48);
        }
        10 => zoom(world, 0.95),
        20 => zoom(world, 3.),
        30 => resize(world, Vec2::new(1600., 900.), 1.25),
        46 => zoom(world, 0.65),
        58 => zoom(world, 0.35),
        70 => {
            resize(world, Vec2::new(1920., 1080.), 1.);
            zoom(world, 0.48);
            world.resource_mut::<Overview>().force_micro();
        }
        _ => {}
    }
    let checkpoint_mode = match phase {
        8 => Some(("selection-tactical", RepresentationLevel::Tactical)),
        18 => Some(("selection-formations", RepresentationLevel::Formations)),
        28 => Some(("selection-macro", RepresentationLevel::Macro)),
        42 => Some(("selection-resized-macro", RepresentationLevel::Macro)),
        54 => Some((
            "selection-resized-formations",
            RepresentationLevel::Formations,
        )),
        66 => Some(("selection-resized-tactical", RepresentationLevel::Tactical)),
        82 => Some(("selection-restored-tactical", RepresentationLevel::Tactical)),
        _ => None,
    };
    caption(
        world,
        format!(
            "Project Echelon / paused selection persistence\n{} / phase {phase}: 3 physical HQ identities retained",
            world.resource::<Overview>().label()
        ),
    );
    if let Some((name, mode)) = checkpoint_mode {
        assert_eq!(world.resource::<Overview>().level, mode, "{name}");
        let sweep = world.resource::<Probe>().view_sweep.as_ref().unwrap();
        let line = format!(
            "PASS {name}: units={:?}; formations={:?}; macro_generation={}; macro_source_visits={}; micro_generation={}; camera_source_visits=0; exact paused GameState\n",
            sweep.units,
            sweep.formations,
            sweep.macro_generation,
            sweep.macro_source_visits,
            sweep.micro_generation
        );
        let mut probe = world.resource_mut::<Probe>();
        probe.assertions += 1;
        probe.checks.push_str(&line);
        capture(world, name);
        checkpoint(world);
    } else if world.resource::<Probe>().frame.is_multiple_of(6) {
        let frame = world.resource::<Probe>().frame;
        capture(world, &format!("clip-{frame:05}"));
    }
    append_timing(world);
    let mut probe = world.resource_mut::<Probe>();
    if phase >= 86 {
        probe.view_sweep = None;
        probe.step = 5;
        probe.phase = 0;
        probe.last_click = Instant::now();
    } else {
        probe.view_sweep.as_mut().unwrap().phase += 1;
    }
}

fn clock_button_point(world: &mut World, wanted: crate::clock::ClockButtonAction) -> Option<Vec2> {
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    world
        .query::<(
            &crate::clock::ClockButtonAction,
            &ComputedNode,
            &UiGlobalTransform,
        )>()
        .iter(world)
        .find(|(action, node, _)| **action == wanted && node.size().min_element() > 0.)
        .map(|(_, _, transform)| transform.affine().translation / scale)
}

fn clock_pointer(world: &mut World) {
    use crate::clock::{ClockButtonAction, SpeedLevel};
    let probe = world.resource::<Probe>();
    let phase = probe.phase;
    let segment = match phase {
        1..=3 => Some((1, 3, ClockButtonAction::SelectSpeed(SpeedLevel::Five))),
        7..=9 => Some((7, 9, ClockButtonAction::PauseToggle)),
        100..=102 => Some((100, 102, ClockButtonAction::PauseToggle)),
        106..=108 => Some((
            106,
            108,
            ClockButtonAction::SelectSpeed(probe.clock_original_speed),
        )),
        _ => None,
    };
    if let Some((press, _, action)) = segment
        && phase == press
    {
        let point = clock_button_point(world, action).expect("laid-out clock button");
        world.resource_mut::<Probe>().pointer = Some(point);
    }
    let point = segment.and(world.resource::<Probe>().pointer);
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|point| point * scale));
    }
    if let Some((press, release, _)) = segment {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        if phase > press {
            mouse.clear();
        }
        if phase == release {
            mouse.release(MouseButton::Left);
        }
    }
}

fn clock_route(world: &mut World) {
    use crate::clock::ClockControl;
    let phase = world.resource::<Probe>().phase;
    if phase == 0 {
        assert!(world.resource::<ClockControl>().is_paused());
        let tick = world
            .resource::<SimulationResource>()
            .clock()
            .elapsed()
            .value();
        let original = world.resource::<ClockControl>().speed();
        let selection = (
            selected(world),
            world.resource::<FormationSelection>().iter().collect(),
        );
        let mut probe = world.resource_mut::<Probe>();
        probe.clock_start_tick = tick;
        probe.clock_original_speed = original;
        probe.clock_selection = Some(selection);
    }
    let state = world.resource::<SimulationResource>().state();
    let baseline = world.resource::<Probe>().baseline.as_ref().unwrap();
    assert_eq!(hqs(state), hqs(baseline));
    assert_eq!(
        state
            .units()
            .map(ech_sim::Unit::id)
            .collect::<BTreeSet<_>>(),
        baseline.units().map(ech_sim::Unit::id).collect()
    );
    assert_eq!(state.oob().definition(), baseline.oob().definition());
    for unit in baseline.units() {
        assert_eq!(
            state.order(unit.id()),
            baseline.order(unit.id()),
            "clock navigation issues no movement"
        );
        assert_eq!(
            state.destination_intent(unit.id()),
            baseline.destination_intent(unit.id()),
            "clock navigation issues no destination intent"
        );
    }
    let tick_delta = state.clock().elapsed().value() - world.resource::<Probe>().clock_start_tick;
    let selection = world.resource::<Probe>().clock_selection.as_ref().unwrap();
    assert_eq!(selected(world), selection.0);
    assert_eq!(
        world
            .resource::<FormationSelection>()
            .iter()
            .collect::<Vec<_>>(),
        selection.1
    );
    assert!(world.resource::<CommandQueue>().is_empty());
    let paused = world.resource::<ClockControl>().is_paused();
    caption(
        world,
        format!(
            "Project Echelon / framework clock controls\n{} / elapsed ticks after Resume: {tick_delta}",
            if paused { "Paused" } else { "Running" }
        ),
    );
    let mut next = phase + 1;
    if (10..100).contains(&phase) && tick_delta >= 2 {
        assert!(!paused, "actual Resume button started the clock");
        capture(world, "clock-running");
        next = 100;
    } else if phase == 110 {
        assert!(paused, "actual Pause button stopped the clock");
        assert!(tick_delta >= 2);
        assert_eq!(
            world.resource::<ClockControl>().speed(),
            world.resource::<Probe>().clock_original_speed
        );
        let mut probe = world.resource_mut::<Probe>();
        probe.assertions += 1;
        probe.checks.push_str(&format!("PASS Resume/Pause: elapsed_ticks={tick_delta}; exact UnitId/HQ sets, OOB, logical selection and absent movement/destination orders retained; elapsed simulation state permitted\n"));
        capture(world, "clock-paused");
        checkpoint(world);
    } else if world.resource::<Probe>().frame.is_multiple_of(6) {
        let frame = world.resource::<Probe>().frame;
        capture(world, &format!("clip-{frame:05}"));
    }
    append_timing(world);
    let mut probe = world.resource_mut::<Probe>();
    probe.clock_frames += 1;
    assert!(
        probe.clock_frames <= 120,
        "native clock route has a 120-frame work bound"
    );
    probe.phase = next;
    if phase >= 118 {
        checkpoint(world);
        eprintln!(
            "Project Echelon command input probe PASS: {} checkpoints; framework pointer only",
            world.resource::<Probe>().assertions
        );
        world.write_message(AppExit::Success);
    }
}

fn append_timing(world: &mut World) {
    let frame = world.resource::<Probe>().frame;
    let step = world.resource::<Probe>().step;
    let phase = world
        .resource::<Probe>()
        .view_sweep
        .as_ref()
        .map_or(world.resource::<Probe>().phase, |sweep| 200 + sweep.phase);
    let state = world.resource::<SimulationResource>().state();
    let physical_units = state.units().len();
    let physical_hqs = hqs(state).len();
    let tick = state.clock().elapsed().value();
    let generation = world
        .resource::<crate::macro_units::MacroUnitCache>()
        .generation;
    let units = selected(world)
        .iter()
        .map(|id| id.value().to_string())
        .collect::<Vec<_>>()
        .join("|");
    let formations = world
        .resource::<FormationSelection>()
        .iter()
        .map(|id| id.value().to_string())
        .collect::<Vec<_>>()
        .join("|");
    let mut probe = world.resource_mut::<Probe>();
    let interval = probe.interval_ns;
    let wall = probe.started.elapsed().as_nanos();
    probe.csv.push_str(&format!("{frame},{step},{phase},{interval},{wall},{units},{formations},{physical_units},{physical_hqs},{generation},{tick}\n"));
}

fn route(world: &mut World) {
    let frame = world.resource::<Probe>().frame;
    let step = world.resource::<Probe>().step;
    if frame < 80 {
        if frame == 70 {
            capture(world, "00-initial");
        }
        return;
    }
    if world.resource::<Probe>().view_sweep.is_some() {
        view_sweep(world);
        return;
    }
    if step >= 16 {
        if world.resource::<Probe>().normal_sources {
            checkpoint(world);
            eprintln!(
                "Project Echelon normal-scenario grouping PASS: {} checkpoints; Corps paused and Army running admission; framework pointer and OOB row inputs, no OS gestures",
                world.resource::<Probe>().assertions
            );
            world.write_message(AppExit::Success);
            return;
        }
        clock_route(world);
        return;
    }
    let phase = world.resource::<Probe>().phase;
    if phase == 0 {
        let mut probe = world.resource_mut::<Probe>();
        probe.toolbar_attempts = 0;
        probe.toolbar_wait_frame = 0;
        if step == 9 {
            let tick = world
                .resource::<SimulationResource>()
                .state()
                .clock()
                .elapsed()
                .value();
            let mut probe = world.resource_mut::<Probe>();
            probe.running_start_tick = tick;
            probe.running_started = Some(Instant::now());
        }
        if let Some(Gesture::Unit(id, _) | Gesture::GuardedRight(id)) =
            gesture(world.resource::<Probe>())
        {
            focus_unit(world, id);
        }
        if let Some(Gesture::Formation(id, _)) = gesture(world.resource::<Probe>()) {
            let name = world
                .resource::<SimulationResource>()
                .state()
                .oob()
                .formation(id)
                .expect("existing OOB hierarchy source")
                .technical_label()
                .to_owned();
            world
                .resource_mut::<crate::oob_panel::OobPanelState>()
                .configure_hierarchy_probe_view(&name);
            if !world
                .resource::<crate::hud::HudLayout>()
                .visible(crate::hud::HudPanel::Oob)
            {
                assert!(crate::hud_probe::click_hud_button(world, "OOB"));
            }
        }
        world.resource_mut::<Probe>().pointer = None;
        let label = format!(
            "Project Echelon / framework pointer capture\nStep {}/16: {:?}",
            step + 1,
            gesture(world.resource::<Probe>())
        );
        for mut text in world
            .query_filtered::<&mut Text, With<ProbeCaption>>()
            .iter_mut(world)
        {
            text.0 = label.clone();
        }
    }
    // Opening Inspect can resize the map. The camera stamp correctly closes
    // the transient stack list, so reopen it using the settled marker.
    if phase == 25
        && let Some(Gesture::Unit(id, _)) = gesture(world.resource::<Probe>())
        && unit_group(world, id).is_some()
        && world
            .resource::<crate::counter_access::CounterAccess>()
            .open
            .is_none()
    {
        let mut probe = world.resource_mut::<Probe>();
        probe.toolbar_attempts += 1;
        assert!(
            probe.toolbar_attempts <= 2,
            "stack remains unavailable for {id:?}"
        );
        probe.phase = 10;
        return;
    }
    if phase == 30 && world.resource::<Probe>().last_click.elapsed().as_secs_f32() < 0.7 {
        return;
    }
    if phase == 30
        && let Some(Gesture::Button(action)) = gesture(world.resource::<Probe>())
        && !prepare_hierarchy_button(world, action)
    {
        return;
    }
    if step == 9 && phase == 30 {
        assert!(!world.resource::<crate::clock::ClockControl>().is_paused());
        let state = world.resource::<SimulationResource>().state();
        if state.clock().elapsed().value() <= world.resource::<Probe>().running_start_tick {
            assert!(
                world
                    .resource::<Probe>()
                    .running_started
                    .expect("running wait began")
                    .elapsed()
                    .as_secs()
                    < 20,
                "ordinary clock advances within the bounded native wait"
            );
            append_timing(world);
            return;
        }
        let state = state.clone();
        let probe = world.resource::<Probe>();
        let before = probe.baseline.as_ref().expect("pre-Resume baseline");
        assert_eq!(
            state.oob().definition(),
            before.oob().definition(),
            "elapsed ordinary work changes no hierarchy"
        );
        assert_eq!(
            state
                .units()
                .map(ech_sim::Unit::id)
                .collect::<BTreeSet<_>>(),
            before
                .units()
                .map(ech_sim::Unit::id)
                .collect::<BTreeSet<_>>()
        );
        assert_hierarchy_sources_unchanged(before, &state, probe.hqs, probe.corps_hq);
        let elapsed = state.clock().elapsed().value();
        let start = probe.running_start_tick;
        let mut probe = world.resource_mut::<Probe>();
        probe.baseline = Some(state);
        probe.assertions += 1;
        probe.checks.push_str(&format!("PASS real running clock before Form Army: start_tick={start}; current_tick={elapsed}; exact source HQs, Battalions, orders, UnitIds and OOB retained\n"));
    }
    if phase == 31 && matches!(step, 5 | 9) {
        assert!(world.resource::<CommandQueue>().is_empty());
        crate::personnel_ui::confirm_review(world);
    }
    if phase == 35 {
        verify(world);
        capture(world, &format!("step-{step:02}"));
        checkpoint(world);
    }
    // Resume (27..29), Form Army (31..33) and Pause (37..39) use
    // framework pointer press/hold/release on their rendered controls.
    if step == 9 && phase == 31 {
        assert!(!world.resource::<CommandQueue>().is_empty());
        assert!(!world.resource::<crate::clock::ClockControl>().is_paused());
    }
    if step == 9 && phase == 32 {
        assert!(!world.resource::<crate::clock::ClockControl>().is_paused());
        assert!(matches!(
            world.resource::<CommandOutcome>().result,
            Some(CommandResult::ArmyFormation(
                ech_sim::ArmyFormationResult::Created { .. }
            ))
        ));
        world.resource_mut::<Probe>().running_admission = true;
    }
    if step == 9 && phase == 40 {
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        let state = world.resource::<SimulationResource>().state().clone();
        world.resource_mut::<Probe>().baseline = Some(state);
    }
    let opened = phase == 15
        && world
            .resource::<crate::counter_access::CounterAccess>()
            .open
            .is_some();
    if opened {
        capture(world, &format!("step-{step:02}-access-open"));
    }
    if frame.is_multiple_of(6) && phase != 35 && !opened {
        capture(world, &format!("clip-{frame:05}"));
    }
    append_timing(world);
    if step == 4 && phase >= 42 {
        let macros = world.resource::<crate::macro_units::MacroUnitCache>();
        let sweep = ViewSweep {
            phase: 0,
            units: selected(world),
            formations: world.resource::<FormationSelection>().iter().collect(),
            macro_generation: macros.generation,
            macro_source_visits: macros.source_visits,
            micro_generation: world
                .resource::<crate::units::micro_stacks::MicroStackCache>()
                .content_generation,
        };
        world.resource_mut::<Probe>().view_sweep = Some(sweep);
        return;
    }
    let mut probe = world.resource_mut::<Probe>();
    if phase >= 42 {
        probe.step += 1;
        probe.phase = 0;
        probe.last_click = Instant::now();
    } else {
        probe.phase += 1;
    }
}
