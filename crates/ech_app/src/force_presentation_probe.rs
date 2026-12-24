//! Opt-in paused native renderer evidence for the three force representations.
//! Inputs below are framework press/hold/release events through production
//! dispatch. They do not establish manual desktop or OS pointer testing.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::PathBuf,
    time::Instant,
};

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::{FactionId, FormationId, UnitId, UnitRole};

use crate::{
    macro_units::MacroUnitCache,
    operational_ui::{FormationSelection, InspectorFocus, InspectorState, LocalInspection},
    overview::{Overview, RepresentationLevel, ViewOverride},
    selection::MapSelection,
    session::SessionAppExt,
    simulation::SimulationResource,
    units::micro_stacks::{MicroCounterDiagnostics, MicroStackCache},
};

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u32,
    started: Instant,
    previous: Instant,
    interval_ns: u128,
    timing: String,
    membership: String,
    baseline: Option<ech_sim::GameState>,
    expected: BTreeSet<UnitId>,
    hq: Option<UnitId>,
    battalion: Option<UnitId>,
    formation: Option<FormationId>,
    summary: Option<crate::macro_units::LocalFormationKey>,
    overlap_expected: Option<crate::operational_ui::LocalInspection>,
    access_overlap: Option<AccessOverlapProbe>,
    anchor: Vec3,
    macro_generation: u64,
    micro_generation: u64,
    source_visits: u64,
    highlight_rebuilds: u64,
    expected_highlights: BTreeSet<UnitId>,
    local_presences:
        BTreeMap<crate::macro_units::LocalFormationKey, crate::macro_units::LocalFormationPresence>,
    observed_modes: BTreeSet<String>,
    pointer: Option<Vec2>,
    assertions: usize,
}

/// Supplemental access-browser evidence. These are captured source identities,
/// never recipients inferred from the group being inspected.
struct AccessOverlapProbe {
    origin: LocalInspection,
    target: crate::macro_units::LocalFormationKey,
    hover_point: Vec2,
    members: BTreeSet<UnitId>,
    selected_units: BTreeSet<UnitId>,
    selected_formations: BTreeSet<FormationId>,
}

pub(super) fn install(app: &mut App, directory: PathBuf) {
    for name in [
        "ECH_COUNTER_CAPTURE",
        "ECH_COUNTER_READABILITY_CAPTURE",
        "ECH_INSPECTOR_CAPTURE",
        "ECH_OVERVIEW_CAPTURE",
    ] {
        assert!(std::env::var_os(name).is_none(), "one capture route only");
    }
    let now = Instant::now();
    app.insert_resource(Probe {
        directory,
        frame: 0,
        started: now,
        previous: now,
        interval_ns: 0,
        timing: "frame,stage,mode,inter_frame_ns,schedule_wall_ns,macro_generation,micro_generation,micro_source_visits,micro_update_us,micro_projection_us,formation_projection_us,published_counters,physical_units,tick,access_layout_us,access_membership_visits\n".into(),
        membership: "frame,mode,cache_units,eligible_units,published_units,offscreen_units,reconstructed_legacy_published,reconstructed_legacy_suppressed\n".into(),
        baseline: None,
        expected: default(),
        hq: None,
        battalion: None,
        formation: None,
        summary: None,
        overlap_expected: None,
        access_overlap: None,
        anchor: Vec3::ZERO,
        macro_generation: 0,
        micro_generation: 0,
        source_visits: 0,
        highlight_rebuilds: 0,
        expected_highlights: default(),
        local_presences: default(),
        observed_modes: default(),
        pointer: None,
        assertions: 0,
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

fn begin(mut probe: ResMut<Probe>) {
    let now = Instant::now();
    probe.interval_ns = now.duration_since(probe.previous).as_nanos();
    probe.previous = now;
    probe.started = now;
    probe.frame += 1;
}

fn stage(frame: u32) -> &'static str {
    match frame {
        3..=149 => "framework-gestures",
        155..=179 | 466..=509 => "tactical-paused",
        180..=300 | 510..=630 => "continuous-zoom-out",
        315..=344 | 635..=679 => "macro-paused",
        345..=465 | 680..=800 => "continuous-zoom-in",
        825..=869 => "resized-ui125",
        895..=915 => "formation-framework-gestures",
        916..=939 => "overlap-framework-gestures",
        965..=1009 => "terrain-only",
        1021..=1064 => "on-map-overlap-framework-gestures",
        _ => "transition",
    }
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
            fs::write(&path, bytes).expect("write force presentation image");
        });
    eprintln!("Project Echelon force presentation capture: {name}");
}

fn checkpoint(world: &World) {
    let probe = world.resource::<Probe>();
    fs::write(probe.directory.join("frame-times.csv"), &probe.timing).expect("write force timings");
    fs::write(probe.directory.join("membership.csv"), &probe.membership)
        .expect("write exact membership evidence");
}

fn focus(world: &mut World, offset: Vec3) {
    let anchor = world.resource::<Probe>().anchor;
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(anchor + offset);
}

fn resize(world: &mut World, width: f32, height: f32, configured_scale: f32) {
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set(width, height);
    }
    world
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale = configured_scale;
}

/// Use the same face as production dispatch, never a pooled widget identity.
fn hq_face(world: &World) -> Option<Rect> {
    let hq = world.resource::<Probe>().hq?;
    world
        .resource::<MicroCounterDiagnostics>()
        .counters
        .iter()
        .find(|counter| counter.headquarters == Some(hq))
        .map(|counter| counter.rect)
}

fn battalion_face(world: &mut World) -> Option<(UnitId, Rect)> {
    let selected = world.resource::<Probe>().battalion;
    let counters = world.resource::<MicroCounterDiagnostics>().counters.clone();
    let window = world.query::<&Window>().single(world).ok()?;
    let viewport = Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(window.width(), window.height()) / world.resource::<UiScale>().0,
    );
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
        .map(|(node, transform, _, _, _)| computed_rect(node, transform, scale))
        .collect::<Vec<_>>();
    counters.iter().rev().find_map(|counter| {
        if counter.headquarters.is_some() || counter.members.len() != 1 {
            return None;
        }
        let id = *counter.members.first()?;
        if selected.is_some_and(|selected| selected != id) {
            return None;
        }
        let unit = world.resource::<SimulationResource>().unit(id)?;
        if unit.faction() != FactionId::SideA || unit.role() != UnitRole::Battalion {
            return None;
        }
        let corners = [
            counter.rect.min + Vec2::splat(1.),
            counter.rect.max - Vec2::splat(1.),
            Vec2::new(counter.rect.max.x - 1., counter.rect.min.y + 1.),
            Vec2::new(counter.rect.min.x + 1., counter.rect.max.y - 1.),
        ];
        (corners.iter().all(|point| viewport.contains(*point))
            && !blockers
                .iter()
                .any(|rect| corners.iter().any(|point| rect.contains(*point))))
        .then_some((id, counter.rect))
    })
}

fn formation_point(
    world: &mut World,
    requested: Option<crate::macro_units::LocalFormationKey>,
) -> Option<(crate::macro_units::LocalFormationKey, Vec2)> {
    let candidates = world
        .resource::<crate::formation_overview_ui::FormationCounterDiagnostics>()
        .counters
        .clone();
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    let priorities = world
        .query::<(&crate::formation_overview_ui::FormationCounter, &ZIndex)>()
        .iter(world)
        .map(|(counter, priority)| (counter.0, priority.0))
        .collect::<BTreeMap<_, _>>();
    let blockers = world
        .query_filtered::<(
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
            &Node,
        ), With<crate::ui_theme::UiPointerSurface>>()
        .iter(world)
        .filter(|(_, _, visible, inherited, node)| {
            **visible != Visibility::Hidden && inherited.get() && node.display != Display::None
        })
        .map(|(node, transform, _, _, _)| computed_rect(node, transform, scale))
        .collect::<Vec<_>>();
    candidates.iter().rev().find_map(|counter| {
        if counter.key.faction != FactionId::SideA || counter.key.formation.is_none() {
            return None;
        }
        if requested.is_some_and(|key| counter.key != key) {
            return None;
        }
        let mut blockers = blockers.clone();
        blockers.extend(
            candidates
                .iter()
                .filter(|higher| priorities.get(&higher.key) > priorities.get(&counter.key))
                .map(|higher| higher.rect),
        );
        // Inspector focus can raise another counter after the chooser gesture.
        // Sample each rectangular subdivision induced by current blocker edges,
        // using the actual published draw priority rather than stable-key order.
        let mut xs = vec![counter.rect.min.x + 1., counter.rect.max.x - 1.];
        let mut ys = vec![counter.rect.min.y + 1., counter.rect.max.y - 1.];
        for rect in &blockers {
            xs.extend([rect.min.x - 1., rect.max.x + 1.]);
            ys.extend([rect.min.y - 1., rect.max.y + 1.]);
        }
        xs.retain(|x| *x > counter.rect.min.x && *x < counter.rect.max.x);
        ys.retain(|y| *y > counter.rect.min.y && *y < counter.rect.max.y);
        std::iter::once(counter.rect.center())
            .chain(
                xs.iter()
                    .flat_map(|x| ys.iter().map(move |y| Vec2::new(*x, *y))),
            )
            .find(|point| !blockers.iter().any(|rect| rect.contains(*point)))
            .map(|point| (counter.key, point))
    })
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
    if world.resource::<Probe>().frame > 1020 {
        access_overlap_framework_input(world);
        return;
    }
    for mut interaction in world.query::<&mut Interaction>().iter_mut(world) {
        if *interaction == Interaction::Pressed {
            *interaction = Interaction::None;
        }
    }
    let frame = world.resource::<Probe>().frame;
    // Cancel the previous-click cadence between independent face samples so
    // those tests also work on renderers fast enough to draw 20 frames in 0.4s.
    // No motion accompanies these middle-button presses.
    if matches!(frame, 10 | 36 | 56 | 76 | 96 | 928) {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Middle);
    }
    let overlap = world.resource::<Probe>().overlap_expected.is_some();
    let press = (overlap && matches!(frame, 920 | 924))
        || matches!(
            frame,
            3 | 6
                | 12
                | 16
                | 20
                | 30
                | 50
                | 70
                | 90
                | 110
                | 114
                | 140
                | 900
                | 904
                | 916
                | 930
                | 934
        );
    let release = (overlap && matches!(frame, 921 | 925))
        || matches!(
            frame,
            4 | 7
                | 13
                | 17
                | 21
                | 31
                | 51
                | 71
                | 91
                | 111
                | 115
                | 142
                | 901
                | 905
                | 917
                | 931
                | 935
        );
    let held = frame == 141;
    let point = if overlap && matches!(frame, 920 | 924) {
        let point = inspector_overlap_button(world, frame == 924)
            .expect("visible inspector overlap button");
        world.resource_mut::<Probe>().pointer = Some(point);
        Some(point)
    } else if matches!(frame, 916 | 930 | 934) {
        let key = world
            .resource::<Probe>()
            .summary
            .expect("retained summary target");
        let (_, point) = formation_point(world, Some(key))
            .expect("retained summary has an exposed point at its current draw priority");
        world.resource_mut::<Probe>().pointer = Some(point);
        Some(point)
    } else if matches!(frame, 6 | 12 | 16 | 20) {
        let (id, rect) = battalion_face(world)
            .expect("friendly singleton battalion face exposed for full-face pointer probe");
        let point = match frame {
            6 => rect.min + Vec2::splat(1.),
            12 => Vec2::new(rect.max.x - 1., rect.min.y + 1.),
            16 => rect.max - Vec2::splat(1.),
            _ => Vec2::new(rect.min.x + 1., rect.max.y - 1.),
        };
        let mut probe = world.resource_mut::<Probe>();
        probe.battalion = Some(id);
        probe.pointer = Some(point);
        Some(point)
    } else if frame == 900 {
        let (key, point) = formation_point(world, None)
            .expect("friendly local regimental summary exposed for framework gesture");
        let mut probe = world.resource_mut::<Probe>();
        probe.summary = Some(key);
        probe.pointer = Some(point);
        Some(point)
    } else if frame == 904 {
        world.resource::<Probe>().pointer
    } else if press {
        let rect = hq_face(world).expect("friendly physical HQ face visible for pointer probe");
        let point = match frame {
            30 => rect.min + Vec2::splat(1.),
            50 => Vec2::new(rect.max.x - 1., rect.min.y + 1.),
            70 => rect.max - Vec2::splat(1.),
            90 => Vec2::new(rect.min.x + 1., rect.max.y - 1.),
            _ => rect.center(),
        };
        world.resource_mut::<Probe>().pointer = Some(point);
        Some(point)
    } else if release || held {
        world.resource::<Probe>().pointer.map(|point| {
            if matches!(frame, 141 | 142) {
                point + Vec2::new(28., 0.)
            } else {
                point
            }
        })
    } else {
        None
    };
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        // Do not request winit to warp the user's physical desktop pointer.
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|p| p * scale));
    }
    if press || held || release {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        if held || release {
            mouse.clear();
        }
        if release {
            mouse.release(MouseButton::Left);
        }
        eprintln!(
            "Project Echelon framework pointer frame={frame} press={press} release={release} held={held} ui={point:?}"
        );
    }
}

/// Locate real retained access widgets after layout. The supplemental route
/// never assigns Interaction; UiSystems::Focus receives cursor/button input.
fn access_button_point(
    world: &mut World,
    requested: crate::counter_access::AccessAction,
) -> Option<Vec2> {
    if let crate::counter_access::AccessAction::Open(key) = requested {
        return world
            .resource::<Probe>()
            .access_overlap
            .as_ref()
            .filter(|scenario| scenario.origin == key)
            .map(|scenario| scenario.hover_point);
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
            &crate::ui_theme::UiButtonEnabled,
        )>()
        .iter(world)
        .find(|(action, computed, _, visible, node, enabled)| {
            **action == requested
                && visible.get()
                && node.display != Display::None
                && computed.size().min_element() > 0.
                && enabled.0
        })
        .map(|(_, computed, transform, _, _, _)| computed_rect(computed, transform, scale).center())
}

fn access_overlap_framework_input(world: &mut World) {
    use crate::counter_access::AccessAction;
    let frame = world.resource::<Probe>().frame;
    let scenario = world.resource::<Probe>().access_overlap.as_ref();
    let action = scenario.and_then(|scenario| match frame {
        1041 => Some(AccessAction::Open(scenario.origin)),
        1048 => Some(AccessAction::Group(LocalInspection::Formation(
            scenario.target,
        ))),
        1056 => Some(AccessAction::Close),
        _ => None,
    });
    let press = action.is_some();
    let release = scenario.is_some() && matches!(frame, 1042 | 1049 | 1057);
    let point = if let Some(action) = action {
        let point = access_button_point(world, action)
            .expect("supplemental overlap action has a visible, enabled, laid-out button");
        world.resource_mut::<Probe>().pointer = Some(point);
        Some(point)
    } else if release {
        world.resource::<Probe>().pointer
    } else if (1035..=1040).contains(&frame) {
        scenario.map(|scenario| scenario.hover_point)
    } else {
        None
    };
    let scale = world.resource::<UiScale>().0;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(point.map(|point| point * scale));
    }
    if press || release {
        let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
        mouse.press(MouseButton::Left);
        if release {
            mouse.clear();
            mouse.release(MouseButton::Left);
        }
        eprintln!(
            "Project Echelon supplemental overlap pointer frame={frame} action={action:?} press={press} release={release} ui={point:?}"
        );
    }
}

fn overlap_rects(a: Rect, b: Rect) -> bool {
    a.min.x < b.max.x && a.max.x > b.min.x && a.min.y < b.max.y && a.max.y > b.min.y
}

/// Choose only from published local-presence rectangles and cached membership.
/// A small first-page presence lets the probe reconcile every actual row in one
/// screenshot. The simulation and production grouping remain untouched.
fn find_access_overlap(world: &mut World) -> Option<AccessOverlapProbe> {
    let published = world
        .resource::<crate::selection::CounterOverlapState>()
        .published()
        .collect::<Vec<_>>();
    let window = world.query::<&Window>().single(world).ok()?;
    let scale = window.scale_factor() * world.resource::<UiScale>().0;
    let viewport = Vec2::new(window.width(), window.height()) / world.resource::<UiScale>().0;
    let blockers = world
        .query_filtered::<(
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
            &Node,
            &GlobalZIndex,
        ), With<crate::ui_theme::UiPointerSurface>>()
        .iter(world)
        .filter(|(_, _, visible, node, priority)| {
            visible.get() && node.display != Display::None && priority.0 > 15
        })
        .map(|(node, transform, _, _, _)| computed_rect(node, transform, scale))
        .collect::<Vec<_>>();
    for (origin, rect) in &published {
        let LocalInspection::Formation(origin_key) = origin else {
            continue;
        };
        if !Rect::from_corners(Vec2::ZERO, viewport).contains(rect.center())
            || blockers
                .iter()
                .any(|blocker| blocker.contains(rect.center()))
        {
            continue;
        }
        let mut choices = vec![*origin];
        for (key, other) in &published {
            if overlap_rects(*rect, *other) && !choices.contains(key) {
                choices.push(*key);
            }
        }
        let target = choices.iter().take(6).skip(1).find_map(|key| {
            let LocalInspection::Formation(key) = key else {
                return None;
            };
            let presence = world.resource::<MacroUnitCache>().local_presence(key)?;
            (key.faction == FactionId::SideA && (1..=6).contains(&presence.units.len()))
                .then_some((*key, presence.units.iter().copied().collect()))
        });
        let Some((target, members)) = target else {
            continue;
        };
        let Some((_, hover_point)) = formation_point(world, Some(*origin_key)) else {
            continue;
        };
        return Some(AccessOverlapProbe {
            origin: *origin,
            target,
            hover_point,
            members,
            selected_units: world.resource::<MapSelection>().units().iter().collect(),
            selected_formations: world.resource::<FormationSelection>().iter().collect(),
        });
    }
    None
}

fn assert_access_sources(world: &World) {
    let scenario = world
        .resource::<Probe>()
        .access_overlap
        .as_ref()
        .expect("supplemental overlap scenario");
    assert_eq!(
        world
            .resource::<MapSelection>()
            .units()
            .iter()
            .collect::<BTreeSet<_>>(),
        scenario.selected_units,
        "geographical access browsing preserves exact physical command sources"
    );
    assert_eq!(
        world
            .resource::<FormationSelection>()
            .iter()
            .collect::<BTreeSet<_>>(),
        scenario.selected_formations,
        "geographical access browsing preserves exact explicit formation sources"
    );
    authoritative_equality(world);
}

fn trace_access_dispatch(world: &mut World) {
    let window = world
        .query::<&Window>()
        .single(world)
        .expect("probe window");
    let physical = window.physical_cursor_position();
    let focused = window.focused;
    let moving = world
        .resource::<crate::selection::CameraGestureMotion>()
        .moving;
    let frontline = world
        .resource::<crate::frontline::FrontLinePointerCapture>()
        .blocks_map_pointer();
    let mouse = world.resource::<ButtonInput<MouseButton>>();
    eprintln!(
        "Project Echelon access dispatch frame={} focused={focused} camera_moving={moving} frontline_capture={frontline} physical={physical:?} pressed={} released={} open={:?}",
        world.resource::<Probe>().frame,
        mouse.just_pressed(MouseButton::Left),
        mouse.just_released(MouseButton::Left),
        world
            .resource::<crate::counter_access::CounterAccess>()
            .open
    );
    let Some(physical) = physical else {
        return;
    };
    let mut hits = world.query::<(Entity, &ComputedNode, &UiGlobalTransform, &InheritedVisibility, &Node, &bevy::ui::ComputedStackIndex, Option<&Interaction>, Option<&bevy::ui::FocusPolicy>, Option<&crate::counter_access::AccessAction>, Option<&Name>, Option<&Text>)>()
        .iter(world)
        .filter(|(_, computed, transform, visible, node, ..)| visible.get() && node.display != Display::None && computed.contains_point(**transform, physical))
        .map(|(entity, _, _, _, _, stack, interaction, focus, action, name, text)| (stack.0, format!("entity={entity:?} stack={} interaction={interaction:?} focus={focus:?} action={action:?} name={name:?} text={:?}", stack.0, text.map(|text| text.as_str()))))
        .collect::<Vec<_>>();
    hits.sort_by_key(|(stack, _)| std::cmp::Reverse(*stack));
    for (_, hit) in hits {
        eprintln!("Project Echelon access hit {hit}");
    }
}

fn access_overlap_route(world: &mut World) {
    use crate::counter_access::{AccessAction, CounterAccess};
    let frame = world.resource::<Probe>().frame;
    if matches!(frame, 1041 | 1042) {
        trace_access_dispatch(world);
    }
    if frame == 1021 {
        let mut overview = world.resource_mut::<Overview>();
        overview.terrain_only = false;
        overview.view_override = ViewOverride::Formations;
        super::zoom(world, 1.2);
    }
    if frame == 1034 {
        assert_formation(world);
        let scenario = find_access_overlap(world);
        if let Some(scenario) = &scenario {
            eprintln!(
                "Project Echelon supplemental overlap targets: origin={:?}, separate={:?}, exact local members={:?}",
                scenario.origin, scenario.target, scenario.members
            );
        } else {
            let reason = "SKIP: no exposed formation with a separate first-page local presence and an unobstructed on-map browser at scale 1.2.\n";
            eprintln!("Project Echelon supplemental overlap {reason}");
            fs::write(
                world
                    .resource::<Probe>()
                    .directory
                    .join("on-map-overlap.txt"),
                reason,
            )
            .expect("write explicit overlap skip");
        }
        world.resource_mut::<Probe>().access_overlap = scenario;
    }
    if world.resource::<Probe>().access_overlap.is_some() {
        match frame {
            1039 => {
                let origin = world
                    .resource::<Probe>()
                    .access_overlap
                    .as_ref()
                    .expect("scenario")
                    .origin;
                assert!(access_button_point(world, AccessAction::Open(origin)).is_some());
                assert_access_sources(world);
                screenshot(world, "09a-separate-formations-on-map-face");
            }
            1043 => {
                let scenario = world
                    .resource::<Probe>()
                    .access_overlap
                    .as_ref()
                    .expect("scenario");
                assert_eq!(
                    world.resource::<CounterAccess>().open,
                    Some(scenario.origin)
                );
                let action = AccessAction::Group(LocalInspection::Formation(scenario.target));
                assert!(
                    access_button_point(world, action).is_some(),
                    "separate local presence is an accessible group row"
                );
                assert_access_sources(world);
                screenshot(world, "09b-on-map-separate-counter-list");
            }
            1050 => {
                let displayed = world
                    .query::<(
                        &AccessAction,
                        &Node,
                        &ComputedNode,
                        &InheritedVisibility,
                        &crate::ui_theme::UiButtonEnabled,
                    )>()
                    .iter(world)
                    .filter(|(_, node, computed, visible, enabled)| {
                        node.display != Display::None
                            && computed.size().min_element() > 0.
                            && visible.get()
                            && enabled.0
                    })
                    .filter_map(|(action, _, _, _, _)| {
                        if let AccessAction::Unit(id) = action {
                            Some(*id)
                        } else {
                            None
                        }
                    })
                    .collect::<BTreeSet<_>>();
                let scenario = world
                    .resource::<Probe>()
                    .access_overlap
                    .as_ref()
                    .expect("scenario");
                assert_ne!(scenario.origin, LocalInspection::Formation(scenario.target));
                assert_eq!(
                    world.resource::<InspectorState>().focus(),
                    InspectorFocus::Local
                );
                assert_eq!(
                    world.resource::<InspectorState>().local_inspection(),
                    Some(LocalInspection::Formation(scenario.target))
                );
                assert_eq!(
                    displayed, scenario.members,
                    "every visible access row reconciles to the exact separate local presence"
                );
                assert_eq!(
                    world
                        .resource::<MacroUnitCache>()
                        .local_presence(&scenario.target)
                        .expect("published presence")
                        .units
                        .iter()
                        .copied()
                        .collect::<BTreeSet<_>>(),
                    scenario.members
                );
                assert_access_sources(world);
                let evidence = format!(
                    "PASS: native framework cursor/ButtonInput opened the overlapping face and browsed a separate local presence.\n\
                     Origin: {:?}\nSeparate presence: {:?}\nExact displayed local UnitIds: {:?}\n\
                     Preserved physical sources: {:?}\nPreserved explicit formation sources: {:?}\n\
                     Paused GameState unchanged; command queue empty. No Interaction assignment in supplemental route.\n",
                    scenario.origin,
                    scenario.target,
                    scenario.members,
                    scenario.selected_units,
                    scenario.selected_formations
                );
                fs::write(
                    world
                        .resource::<Probe>()
                        .directory
                        .join("on-map-overlap.txt"),
                    evidence,
                )
                .expect("write on-map overlap evidence");
                world.resource_mut::<Probe>().assertions += 1;
                screenshot(world, "09c-on-map-separate-local-members");
            }
            1058 => {
                assert!(
                    world.resource::<CounterAccess>().open.is_none(),
                    "real Close gesture closes access browser"
                );
                assert_access_sources(world);
                world.resource_mut::<Probe>().assertions += 1;
                eprintln!(
                    "Project Echelon native on-map overlap PASS: Open -> separate local presence -> Close; exact member/source IDs and authority preserved"
                );
            }
            _ => {}
        }
    }
    if frame == 1064 {
        authoritative_equality(world);
        checkpoint(world);
        world.write_message(AppExit::Success);
    }
}

/// Use actual laid-out inspector buttons. The second chooser row corresponds
/// to the first covered neighbour after the top-face browse key.
fn inspector_overlap_button(world: &mut World, neighbour: bool) -> Option<Vec2> {
    let scale =
        world.query::<&Window>().single(world).ok()?.scale_factor() * world.resource::<UiScale>().0;
    let parents = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter(|(text, _)| {
            if neighbour {
                text.as_str().contains("current local members")
            } else {
                text.as_str() == "Overlaps"
            }
        })
        .map(|(_, parent)| parent.parent())
        .collect::<Vec<_>>();
    let mut buttons = Vec::new();
    for parent in parents {
        let button = world.get_entity(parent).ok()?;
        if !button.contains::<Button>()
            || !button
                .get::<crate::ui_theme::UiButtonEnabled>()
                .is_some_and(|v| v.0)
        {
            continue;
        }
        let Some((computed, transform)) = button
            .get::<ComputedNode>()
            .zip(button.get::<UiGlobalTransform>())
        else {
            continue;
        };
        if computed.size().min_element() <= 0. {
            continue;
        }
        let mut ancestor = parent;
        let mut inspector = false;
        while let Some(next) = world.get::<ChildOf>(ancestor) {
            ancestor = next.parent();
            if world
                .get::<crate::operational_ui::InspectorPanel>(ancestor)
                .is_some()
            {
                inspector = true;
                break;
            }
        }
        if inspector {
            buttons.push(transform.affine().translation / scale);
        }
    }
    buttons.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));
    buttons.get(usize::from(neighbour)).copied()
}

fn initialize(world: &mut World) {
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    fs::create_dir_all(&world.resource::<Probe>().directory).expect("force evidence directory");
    let simulation = world.resource::<SimulationResource>();
    let baseline = simulation.state().clone();
    let policy = *world.resource::<crate::combat::CombatVisibilityPolicy>();
    let expected = baseline
        .units()
        .filter(|unit| unit.is_on_map() && policy.permits(unit.faction()))
        .map(|unit| unit.id())
        .collect();
    let hq = baseline
        .units()
        .find(|unit| {
            unit.is_on_map()
                && unit.faction() == FactionId::SideA
                && unit.role() == UnitRole::Headquarters
        })
        .expect("scenario has physical friendly HQ");
    let id = hq.id();
    let coordinate = hq.position();
    let center = crate::map_layout::micro_hex_center_xz(coordinate);
    let height = crate::terrain::elevation_to_world_height(
        baseline
            .map()
            .get(coordinate)
            .expect("physical HQ terrain")
            .elevation(),
    );
    let formation = baseline
        .oob()
        .hq_formation_for_unit(id)
        .expect("physical HQ represents formation")
        .id();
    let expected_highlights = baseline
        .oob()
        .effective_descendant_unit_ids(formation, baseline.clock().elapsed())
        .into_iter()
        .chain(std::iter::once(id))
        .filter(|id| baseline.unit(*id).is_some_and(|u| u.is_on_map()))
        .collect();
    let mut probe = world.resource_mut::<Probe>();
    probe.hq = Some(id);
    probe.formation = Some(formation);
    probe.expected = expected;
    probe.expected_highlights = expected_highlights;
    probe.anchor = Vec3::new(center.x, height, center.y);
    probe.baseline = Some(baseline);
    world.resource_mut::<MicroCounterDiagnostics>().enabled = true;
    world
        .resource_mut::<crate::formation_overview_ui::FormationCounterDiagnostics>()
        .enabled = true;
    resize(world, 1920., 1080., 1.);
    world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
    focus(world, Vec3::ZERO);
    super::zoom(world, 0.45);
    eprintln!(
        "Project Echelon force probe: physical HQ={id:?}, formation={formation:?}, occupied={coordinate:?}, framework gestures only, debug={}, CPU={:?}",
        cfg!(debug_assertions),
        std::env::var_os("PROCESSOR_IDENTIFIER")
    );
}

fn assert_battalion_inspection(world: &mut World) {
    let id = world
        .resource::<Probe>()
        .battalion
        .expect("battalion pointer target");
    let coordinate = world
        .resource::<SimulationResource>()
        .unit(id)
        .expect("battalion exists")
        .position();
    assert_eq!(
        world.resource::<MapSelection>().single_selected_unit(),
        Some(id)
    );
    assert_eq!(
        world.resource::<MapSelection>().selected(),
        Some(coordinate)
    );
    assert_eq!(world.resource::<MapSelection>().hovered(), Some(coordinate));
    assert_eq!(
        world.resource::<InspectorState>().focus(),
        InspectorFocus::Unit
    );
    assert!(world.resource::<FormationSelection>().is_empty());
    authoritative_equality(world);
    world.resource_mut::<Probe>().assertions += 1;
}

fn assert_hq_inspection(world: &mut World) {
    let hq = world.resource::<Probe>().hq;
    assert_eq!(world.resource::<MapSelection>().single_selected_unit(), hq);
    assert_eq!(
        world.resource::<InspectorState>().focus(),
        InspectorFocus::Unit
    );
    assert!(world.resource::<FormationSelection>().is_empty());
    let coordinate = world
        .resource::<SimulationResource>()
        .unit(hq.expect("probe HQ"))
        .expect("HQ exists")
        .position();
    assert_eq!(
        world.resource::<MapSelection>().selected(),
        Some(coordinate)
    );
    assert_eq!(world.resource::<MapSelection>().hovered(), Some(coordinate));
    world.resource_mut::<Probe>().assertions += 1;
}

fn assert_formation(world: &mut World) {
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        world.resource::<Probe>().formation
    );
    assert!(world.resource::<MapSelection>().units().is_empty());
    assert_eq!(
        world.resource::<InspectorState>().focus(),
        InspectorFocus::Formation
    );
    world.resource_mut::<Probe>().assertions += 1;
}

fn assert_summary_selection(world: &mut World) {
    let key = world
        .resource::<Probe>()
        .summary
        .expect("summary pointer target");
    assert_eq!(
        world.resource::<FormationSelection>().selected(),
        key.formation
    );
    assert_eq!(
        world.resource::<InspectorState>().focus(),
        InspectorFocus::Formation
    );
    assert!(world.resource::<MapSelection>().units().is_empty());
    let state = world.resource::<SimulationResource>().state();
    let formation = key.formation.expect("explicit formation summary");
    let hq = state
        .oob()
        .formation(formation)
        .and_then(ech_sim::FormationRecord::hq_unit);
    let expected = state
        .oob()
        .effective_descendant_unit_ids(formation, state.clock().elapsed())
        .into_iter()
        .chain(hq)
        .filter(|id| state.unit(*id).is_some_and(|u| u.is_on_map()))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        world.resource::<crate::units::FormationHighlight>().units,
        expected
    );
    let rebuilds = world
        .resource::<crate::units::FormationHighlight>()
        .rebuilds;
    let mut probe = world.resource_mut::<Probe>();
    probe.expected_highlights = expected;
    probe.formation = Some(formation);
    probe.highlight_rebuilds = rebuilds;
    probe.assertions += 1;
}

fn authoritative_equality(world: &World) {
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    assert_eq!(
        world.resource::<SimulationResource>().state(),
        world
            .resource::<Probe>()
            .baseline
            .as_ref()
            .expect("baseline")
    );
    assert!(
        world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
}

fn audit_membership(world: &mut World) {
    let frame = world.resource::<Probe>().frame;
    let mode = world.resource::<Overview>().label();
    let expected = world.resource::<Probe>().expected.clone();
    let macro_cache = world.resource::<MacroUnitCache>();
    let macro_ids = macro_cache
        .summaries
        .values()
        .flat_map(|summary| summary.units.iter().copied())
        .collect::<BTreeSet<_>>();
    assert_eq!(
        macro_ids, expected,
        "macro cache exact physical identity partition"
    );
    assert_eq!(
        macro_ids.len(),
        macro_cache
            .summaries
            .values()
            .map(|summary| summary.units.len())
            .sum::<usize>(),
        "no macro duplicate UnitIds"
    );
    for summary in macro_cache.summaries.values() {
        assert_eq!(
            summary.profile_counts.values().sum::<usize>(),
            summary.battalions,
            "profile composition reconciles with battalions"
        );
    }
    let diagnostics = world.resource::<MicroCounterDiagnostics>();
    assert_eq!(
        diagnostics.cached, expected,
        "tactical cache exact physical identity partition"
    );
    let legacy_published = diagnostics.legacy_published.clone();
    let legacy_suppressed = diagnostics.legacy_suppressed.clone();
    let level = world.resource::<Overview>().level;
    let (cached, eligible, published, offscreen) = if level == RepresentationLevel::Macro {
        let camera = world
            .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
            .single(world)
            .expect("camera");
        let viewport = camera.0.logical_viewport_rect().expect("camera viewport");
        let cache = world.resource::<MacroUnitCache>();
        let expected_published = cache
            .summaries
            .iter()
            .filter(|(key, _)| {
                cache
                    .geometry
                    .get(&key.macro_id)
                    .and_then(|geometry| camera.0.world_to_viewport(camera.1, geometry.center).ok())
                    .is_some_and(|point| {
                        point.is_finite()
                            && point.cmpge(viewport.min).all()
                            && point.cmple(viewport.max).all()
                    })
            })
            .flat_map(|(_, summary)| summary.units.iter().copied())
            .collect::<BTreeSet<_>>();
        let mut published = BTreeSet::new();
        for (counter, node, visibility) in world
            .query::<(&crate::macro_overview_ui::MacroCounter, &Node, &Visibility)>()
            .iter(world)
        {
            if node.display != Display::None && *visibility != Visibility::Hidden {
                let cache = world.resource::<MacroUnitCache>();
                published.extend(cache.summaries[&counter.0].units.iter().copied());
            }
        }
        assert_eq!(
            published, expected_published,
            "every in-frustum macro has an actual visible widget; optional labels and capacity cannot remove IDs"
        );
        let offscreen = macro_ids.difference(&published).copied().collect();
        (macro_ids.clone(), macro_ids, published, offscreen)
    } else {
        let diagnostics = world.resource::<MicroCounterDiagnostics>();
        let mut eligible = diagnostics.eligible.clone();
        let mut published = diagnostics.published.clone();
        let mut offscreen = diagnostics.offscreen.clone();
        if level == RepresentationLevel::Formations {
            let formations =
                world.resource::<crate::formation_overview_ui::FormationCounterDiagnostics>();
            assert!(
                eligible.is_disjoint(&formations.eligible),
                "physical HQs never enter regiment counts"
            );
            eligible.extend(formations.eligible.iter().copied());
            published.extend(formations.published.iter().copied());
            offscreen.extend(formations.offscreen.iter().copied());
        }
        let mut expected = expected;
        if level == RepresentationLevel::Formations
            && world.resource::<Overview>().only_isolated_hqs()
        {
            let sim = world.resource::<SimulationResource>();
            expected.retain(|id| {
                sim.unit(*id).is_some_and(|unit| {
                    unit.role() != ech_sim::UnitRole::Headquarters
                        || !sim
                            .state()
                            .occupants_at(unit.position())
                            .iter()
                            .any(|&other| {
                                sim.unit(other).is_some_and(|candidate| {
                                    candidate.faction() == unit.faction()
                                        && candidate.role() == ech_sim::UnitRole::Battalion
                                })
                            })
                })
            });
        }
        assert_eq!(
            eligible, expected,
            "active layers partition every physical UnitId"
        );
        (expected, eligible, published, offscreen)
    };
    assert!(
        published.is_disjoint(&offscreen),
        "published and culled IDs cannot overlap"
    );
    assert_eq!(
        published
            .union(&offscreen)
            .copied()
            .collect::<BTreeSet<_>>(),
        eligible,
        "every eligible ID has a publication or offscreen reason"
    );
    let row = format!(
        "{frame},{mode},\"{cached:?}\",\"{eligible:?}\",\"{published:?}\",\"{offscreen:?}\",\"{legacy_published:?}\",\"{legacy_suppressed:?}\"\n"
    );
    let mut probe = world.resource_mut::<Probe>();
    probe.membership.push_str(&row);
    probe.observed_modes.insert(mode.into());
}

fn audit_alignment(world: &mut World) {
    let (camera, transform) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .map(|(camera, transform)| (camera.clone(), *transform))
        .expect("current camera");
    let ui_scale = world.resource::<UiScale>().0;
    let diagnostics = world.resource::<MicroCounterDiagnostics>();
    let mut largest = 0.0_f32;
    for counter in &diagnostics.counters {
        let center = crate::map_layout::micro_hex_center_xz(counter.coordinate);
        let height = world
            .resource::<SimulationResource>()
            .tile(counter.coordinate)
            .map(|tile| crate::terrain::elevation_to_world_height(tile.elevation()))
            .expect("occupied terrain");
        let projected_surface = camera
            .world_to_viewport(&transform, Vec3::new(center.x, height, center.y))
            .expect("visible occupied terrain")
            / ui_scale;
        assert!(
            counter.anchor.distance(projected_surface) <= 0.01,
            "anchor follows current terrain/camera projection after pan"
        );
        let occupants = world
            .resource::<SimulationResource>()
            .state()
            .occupants_at(counter.coordinate);
        if occupants.len() == 1 {
            let error = counter.rect.center().distance(counter.anchor);
            largest = largest.max(error);
            assert!(
                error <= 0.01,
                "singleton face/occupied terrain projection error={error}"
            );
        }
        assert!(
            counter
                .rect
                .center()
                .distance(counter.anchor + counter.offset)
                <= 0.01
        );
    }
    eprintln!(
        "Project Echelon singleton face alignment frame={} maximum_error_ui_pixels={largest}",
        world.resource::<Probe>().frame
    );
}

fn computed_rect(node: &ComputedNode, transform: &UiGlobalTransform, scale: f32) -> Rect {
    let half = node.size() * 0.5;
    let min = transform.affine().transform_point2(-half) / scale;
    let max = transform.affine().transform_point2(half) / scale;
    Rect::from_corners(min, max)
}

fn assert_draw_rect(expected: Rect, actual: Rect) {
    // Bevy's final layout rounds to physical display pixels. Authored/picking
    // geometry must agree within one logical UI pixel after that rounding.
    assert!(
        (expected.min - actual.min).abs().max_element() <= 1.0,
        "rendered minimum differs from current picking bounds: expected={expected:?} actual={actual:?}"
    );
    assert!(
        (expected.max - actual.max).abs().max_element() <= 1.0,
        "rendered maximum differs from current picking bounds: expected={expected:?} actual={actual:?}"
    );
}

/// Compare Bevy's final paint order, including counter artwork descendants,
/// with the panels that production picking treats as blocking surfaces.
fn audit_panel_layers(world: &mut World) {
    let counter_roots = world
        .query_filtered::<(Entity, &Node, &Visibility, &InheritedVisibility), Or<(
            With<crate::units::CounterIdentityLabel>,
            With<crate::formation_overview_ui::FormationCounter>,
            With<crate::macro_overview_ui::MacroCounter>,
        )>>()
        .iter(world)
        .filter(|(_, node, visible, inherited)| {
            node.display != Display::None && **visible != Visibility::Hidden && inherited.get()
        })
        .map(|(entity, _, _, _)| entity)
        .collect::<Vec<_>>();
    let mut pending = counter_roots.clone();
    let mut highest_counter = 0;
    while let Some(entity) = pending.pop() {
        if let Some(index) = world.get::<bevy::ui::ComputedStackIndex>(entity) {
            highest_counter = highest_counter.max(index.0);
        }
        if let Some(children) = world.get::<Children>(entity) {
            pending.extend(children.iter());
        }
    }
    let mut panels = Vec::new();
    for (entity, node, visible, inherited, computed, stack) in world
        .query_filtered::<(
            Entity,
            &Node,
            &Visibility,
            &InheritedVisibility,
            &ComputedNode,
            &bevy::ui::ComputedStackIndex,
        ), (
            With<crate::ui_theme::UiPointerSurface>,
            Without<crate::units::CounterIdentityLabel>,
        )>()
        .iter(world)
    {
        if node.display == Display::None
            || *visible == Visibility::Hidden
            || !inherited.get()
            || computed.size().min_element() <= 0.
        {
            continue;
        }
        panels.push(entity);
        assert!(
            stack.0 > highest_counter,
            "blocking panel {entity:?} paint index {} must exceed every counter descendant index {highest_counter}",
            stack.0
        );
    }
    let mut pending = panels.clone();
    while let Some(entity) = pending.pop() {
        if world
            .get::<ComputedNode>(entity)
            .is_some_and(|node| node.size().min_element() > 0.)
            && world
                .get::<InheritedVisibility>(entity)
                .is_some_and(|visible| visible.get())
            && let Some(stack) = world.get::<bevy::ui::ComputedStackIndex>(entity)
        {
            assert!(
                stack.0 > highest_counter,
                "blocking panel artwork/text {entity:?} escaped below a counter"
            );
        }
        if let Some(children) = world.get::<Children>(entity) {
            pending.extend(children.iter());
        }
    }
    assert!(!counter_roots.is_empty() && !panels.is_empty());
    eprintln!(
        "Project Echelon panel/counter paint ordering PASS: frame={}, panels={}, counter_roots={}, highest_counter_index={highest_counter}",
        world.resource::<Probe>().frame,
        panels.len(),
        counter_roots.len()
    );
}

/// Independently inspect published widgets, after layout, instead of trusting
/// an intended counter count. Every visible face contributes its actual IDs.
fn audit_published_widgets(world: &mut World) {
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("window")
        .scale_factor()
        * world.resource::<UiScale>().0;
    let counters = world.resource::<MicroCounterDiagnostics>().counters.clone();
    let mut actual = BTreeSet::new();
    for (slot, node, visible, computed, transform) in world
        .query::<(
            &crate::units::CounterIdentityLabel,
            &Node,
            &Visibility,
            &ComputedNode,
            &UiGlobalTransform,
        )>()
        .iter(world)
    {
        if *visible == Visibility::Hidden || node.display == Display::None {
            continue;
        }
        let counter = counters
            .get(slot.0)
            .expect("published tactical widget has matching current identity");
        assert_draw_rect(counter.rect, computed_rect(computed, transform, scale));
        actual.extend(counter.members.iter().copied());
    }
    assert_eq!(
        actual,
        world.resource::<MicroCounterDiagnostics>().published,
        "actual tactical widget UnitIds equal published picking identities"
    );
    let counters = world
        .resource::<crate::formation_overview_ui::FormationCounterDiagnostics>()
        .counters
        .clone();
    let mut actual = BTreeSet::new();
    for (key, node, visible, computed, transform) in world
        .query::<(
            &crate::formation_overview_ui::FormationCounter,
            &Node,
            &Visibility,
            &ComputedNode,
            &UiGlobalTransform,
        )>()
        .iter(world)
    {
        if *visible == Visibility::Hidden || node.display == Display::None {
            continue;
        }
        let counter = counters
            .iter()
            .find(|counter| counter.key == key.0)
            .expect("published formation widget has matching current identity");
        assert_draw_rect(counter.rect, computed_rect(computed, transform, scale));
        assert!(
            counter.anchor.is_finite(),
            "formation world projection is finite"
        );
        actual.extend(counter.members.iter().copied());
    }
    assert_eq!(
        actual,
        world
            .resource::<crate::formation_overview_ui::FormationCounterDiagnostics>()
            .published,
        "actual formation widget UnitIds equal published picking identities"
    );
    for (node, visible, computed, transform) in world.query_filtered::<(&Node,&Visibility,&ComputedNode,&UiGlobalTransform),With<crate::macro_overview_ui::MacroCounter>>().iter(world) {
        if *visible == Visibility::Hidden || node.display == Display::None {continue;}
        let (Val::Px(left),Val::Px(top),Val::Px(width),Val::Px(height)) = (node.left,node.top,node.width,node.height) else {panic!("macro face uses explicit published bounds");};
        assert_draw_rect(Rect::from_corners(Vec2::new(left,top),Vec2::new(left+width,top+height)),computed_rect(computed,transform,scale));
    }
}

fn record_timing(world: &mut World) {
    let probe = world.resource::<Probe>();
    let frame = probe.frame;
    let interval = probe.interval_ns;
    let wall = probe.started.elapsed().as_nanos();
    let mode = world.resource::<Overview>().label();
    let generation = world.resource::<MacroUnitCache>().generation;
    let micro = world.resource::<MicroStackCache>();
    let micro_generation = micro.content_generation;
    let visits = micro.last_source_visits;
    let update_us = micro.last_update_micros;
    let projection_us = world
        .resource::<MicroCounterDiagnostics>()
        .projection_micros;
    let formation_projection_us = world
        .resource::<crate::formation_overview_ui::FormationCounterDiagnostics>()
        .projection_micros;
    let published_counters = world.resource::<MicroCounterDiagnostics>().counters.len()
        + world
            .resource::<crate::formation_overview_ui::FormationCounterDiagnostics>()
            .counters
            .len()
        + world
            .resource::<crate::macro_overview_ui::MacroCounterDiagnostics>()
            .visible;
    let physical_units = world.resource::<Probe>().expected.len();
    let tick = world
        .resource::<SimulationResource>()
        .clock()
        .elapsed()
        .value();
    let access = world.resource::<crate::counter_access::CounterAccess>();
    let access_layout_us = access.layout_micros;
    let access_membership_visits = access.membership_source_visits;
    let row = format!(
        "{frame},{},{mode},{interval},{wall},{generation},{micro_generation},{visits},{update_us},{projection_us},{formation_projection_us},{published_counters},{physical_units},{tick},{access_layout_us},{access_membership_visits}\n",
        stage(frame)
    );
    world.resource_mut::<Probe>().timing.push_str(&row);
}

fn route(world: &mut World) {
    let frame = world.resource::<Probe>().frame;
    record_timing(world);
    if frame == 1 {
        initialize(world);
        return;
    }
    if frame >= 3 {
        audit_membership(world);
        audit_published_widgets(world);
    }
    if frame > 1020 {
        access_overlap_route(world);
        return;
    }
    if matches!(frame, 3 | 188 | 206 | 825 | 895 | 926 | 965) {
        audit_panel_layers(world);
    }
    if matches!(frame, 4 | 31 | 51 | 71 | 91 | 111) {
        assert_hq_inspection(world);
    }
    if matches!(frame, 7 | 13 | 17 | 21) {
        assert_battalion_inspection(world);
    }
    if matches!(frame, 115 | 142 | 300 | 465 | 630 | 800 | 1020) {
        assert_formation(world);
    }
    match frame {
        3 => {
            audit_alignment(world);
            let macro_generation = world.resource::<MacroUnitCache>().generation;
            let micro_generation = world.resource::<MicroStackCache>().content_generation;
            let source_visits = world.resource::<MacroUnitCache>().source_visits;
            let local_presences = world.resource::<MacroUnitCache>().local_formations.clone();
            let mut probe = world.resource_mut::<Probe>();
            probe.macro_generation = macro_generation;
            probe.micro_generation = micro_generation;
            probe.source_visits = source_visits;
            probe.local_presences = local_presences;
        }
        26 => screenshot(world, "01-spawn-tactical"),
        120 => {
            assert_eq!(
                world.resource::<crate::units::FormationHighlight>().units,
                world.resource::<Probe>().expected_highlights
            );
            let rebuilds = world
                .resource::<crate::units::FormationHighlight>()
                .rebuilds;
            world.resource_mut::<Probe>().highlight_rebuilds = rebuilds;
            screenshot(world, "02-hq-double-click-formation");
        }
        165 => screenshot(world, "03-tactical-before-zoom"),
        810 => {
            resize(world, 1280., 800., 1.25);
            super::zoom(world, 0.45);
        }
        825 => {
            audit_alignment(world);
            screenshot(world, "06-resized-ui125-tactical");
        }
        835 => focus(world, Vec3::X * 3.),
        836 | 846 => audit_alignment(world),
        845 => focus(world, Vec3::ZERO),
        870 => {
            resize(world, 1920., 1080., 1.);
            super::zoom(world, 1.2);
        }
        895 => screenshot(world, "07-middle-formations"),
        901 => {
            assert_eq!(
                world.resource::<InspectorState>().focus(),
                InspectorFocus::Local
            );
            assert_eq!(
                world.resource::<InspectorState>().local_inspection(),
                world
                    .resource::<Probe>()
                    .summary
                    .map(crate::operational_ui::LocalInspection::Formation)
            );
        }
        910 => {
            assert_summary_selection(world);
            screenshot(world, "07b-regimental-summary-formation-selection");
        }
        918 => {
            let expected = world
                .resource::<crate::selection::CounterOverlapState>()
                .choices
                .get(1)
                .copied();
            world.resource_mut::<Probe>().overlap_expected = expected;
            eprintln!(
                "Project Echelon native overlap neighbour: {expected:?}; None means no overlapping neighbour at this route target"
            );
        }
        926 => {
            if let Some(expected) = world.resource::<Probe>().overlap_expected {
                assert_eq!(
                    world.resource::<InspectorState>().local_inspection(),
                    Some(expected)
                );
                assert_eq!(
                    world.resource::<InspectorState>().focus(),
                    InspectorFocus::Local
                );
                assert_eq!(
                    world.resource::<FormationSelection>().selected(),
                    world.resource::<Probe>().formation
                );
                assert!(world.resource::<MapSelection>().units().is_empty());
                authoritative_equality(world);
                world.resource_mut::<Probe>().assertions += 1;
                screenshot(world, "07c-overlap-neighbour-inspector");
                eprintln!(
                    "Project Echelon native overlap chooser PASS: exact neighbour inspector, stable unit/formation selection and authority"
                );
            }
        }
        938 => assert_summary_selection(world),
        940 => {
            world.resource_mut::<Overview>().terrain_only = true;
            super::zoom(world, 5.);
        }
        965 => screenshot(world, "08-terrain-only-macro"),
        1020 => {
            authoritative_equality(world);
            let probe = world.resource::<Probe>();
            assert_eq!(
                world.resource::<MacroUnitCache>().generation,
                probe.macro_generation
            );
            assert_eq!(
                world.resource::<MicroStackCache>().content_generation,
                probe.micro_generation
            );
            assert_eq!(world.resource::<MicroStackCache>().last_source_visits, 0);
            assert_eq!(
                world.resource::<MacroUnitCache>().source_visits,
                probe.source_visits
            );
            assert_eq!(
                world.resource::<MacroUnitCache>().local_formations,
                probe.local_presences
            );
            assert_eq!(
                world
                    .resource::<crate::units::FormationHighlight>()
                    .rebuilds,
                probe.highlight_rebuilds
            );
            assert_eq!(
                world.resource::<crate::units::FormationHighlight>().units,
                probe.expected_highlights
            );
            assert!(
                probe
                    .observed_modes
                    .iter()
                    .any(|label| label.contains("Tactical"))
            );
            assert!(
                probe
                    .observed_modes
                    .iter()
                    .any(|label| label.contains("Formations"))
            );
            assert!(
                probe
                    .observed_modes
                    .iter()
                    .any(|label| label.contains("Macro"))
            );
            fs::write(probe.directory.join("frame-times.csv"), &probe.timing)
                .expect("write force timings");
            fs::write(probe.directory.join("membership.csv"), &probe.membership)
                .expect("write exact membership evidence");
            eprintln!(
                "Project Echelon force probe PASS: {} pointer/persistence assertions; exact paused GameState, empty command queue, stable cached hierarchy, modes={:?}. Timing is main-world wall time with opt-in diagnostic overhead, not GPU or simulation entity reduction.",
                probe.assertions, probe.observed_modes
            );
        }
        _ => {}
    }
    let segment = match frame {
        180..=300 => Some((180, false, 1)),
        345..=465 => Some((345, true, 1)),
        510..=630 => Some((510, false, 2)),
        680..=800 => Some((680, true, 2)),
        _ => None,
    };
    if let Some((start, inward, pass)) = segment {
        let fraction = (frame - start) as f32 / 120.;
        let scale = if inward {
            5. + (0.45 - 5.) * fraction
        } else {
            0.45 + (5. - 0.45) * fraction
        };
        super::zoom(world, scale);
        if pass == 1 && (frame - start).is_multiple_of(10) {
            let direction = if inward { "in" } else { "out" };
            screenshot(world, &format!("zoom-{direction}-{:03}", frame - start));
        }
    }
}
