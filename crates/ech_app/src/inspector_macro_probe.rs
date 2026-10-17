//! Opt-in native evidence for inspector selection and geographical force totals.
//! Pointer events are automated Bevy inputs, not a claim of manual OS testing.
use crate::ui_button::{UiButton as Button, UiInteraction as Interaction};
use std::{collections::BTreeMap, fs, path::PathBuf};

use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use ech_sim::{FactionId, UnitId, UnitRole};

use crate::{
    counter_style::{CounterContent, CounterSymbol, FORCE_TOTAL_SIZE, spawn_counter},
    macro_units::{MacroGeometry, MacroId, MacroKey, MacroSummary, MacroUnitCache},
    operational_ui::{InspectorFocus, InspectorState, LocalInspection},
    overview::{Overview, ViewOverride},
    session::SessionAppExt,
    simulation::SimulationResource,
};

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u32,
    baseline: Option<ech_sim::GameState>,
    summaries: BTreeMap<MacroKey, MacroSummary>,
    geometry: BTreeMap<MacroId, MacroGeometry>,
    macro_generation: u64,
    micro_generation: u64,
    hq: Option<UnitId>,
    inspected: Option<MacroKey>,
    member: Option<UnitId>,
    anchor: Vec3,
    overview_audit: bool,
    coverage_problem: bool,
}

pub(super) fn install(app: &mut App, directory: PathBuf) {
    for variable in [
        "ECH_COUNTER_READABILITY_CAPTURE",
        "ECH_COUNTER_CAPTURE",
        "ECH_OVERVIEW_CAPTURE",
        "ECH_DEFENCE_ENCOUNTER_CAPTURE",
    ] {
        assert!(
            std::env::var_os(variable).is_none(),
            "one capture route only"
        );
    }
    app.insert_resource(Probe {
        directory,
        frame: 0,
        baseline: None,
        summaries: default(),
        geometry: default(),
        macro_generation: 0,
        micro_generation: 0,
        hq: None,
        inspected: None,
        member: None,
        anchor: Vec3::ZERO,
        overview_audit: std::env::var_os("ECH_INSPECTOR_OVERVIEW_AUDIT").is_some(),
        coverage_problem: false,
    })
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_session_systems(First, |mut probe: ResMut<Probe>| probe.frame += 1)
    .add_session_systems(Last, route)
    .add_systems(
        PreUpdate,
        (isolate_input, input)
            .chain()
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    );
}

fn isolate_input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    for mut interaction in world.query::<&mut Interaction>().iter_mut(world) {
        if *interaction == Interaction::Pressed {
            *interaction = Interaction::None;
        }
    }
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        // Framework input only: do not ask winit to warp the user's OS cursor.
        window.bypass_change_detection().set_cursor_position(None);
    }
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
            fs::write(&path, bytes).expect("write inspector evidence");
        });
    eprintln!("Project Echelon inspector capture: {name}");
}

fn focus(world: &mut World, offset: Vec3) {
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(world.resource::<Probe>().anchor + offset);
}

fn node_center(node: &Node) -> Option<Vec2> {
    let (Val::Px(left), Val::Px(top), Val::Px(width), Val::Px(height)) =
        (node.left, node.top, node.width, node.height)
    else {
        return None;
    };
    (node.display != Display::None).then_some(Vec2::new(left + width * 0.5, top + height * 0.5))
}

fn counter_point(world: &mut World, headquarters: bool) -> Option<Vec2> {
    world
        .query::<(&CounterContent, &Node, &Visibility)>()
        .iter(world)
        .find_map(|(content, node, visibility)| {
            (content.faction == FactionId::SideA
                && (if headquarters {
                    content.symbol == CounterSymbol::Headquarters
                } else {
                    content.symbol == CounterSymbol::ForceTotal
                })
                && *visibility != Visibility::Hidden)
                .then(|| node_center(node))
                .flatten()
        })
}

/// Locate an actual retained inspector button by its visible text.
fn button_point(world: &mut World, label: &str) -> Option<Vec2> {
    let scale = world.query::<&Window>().single(world).ok()?.scale_factor();
    let texts = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter(|(text, _)| text.as_str() == label || text.as_str().starts_with(label))
        .map(|(_, parent)| parent.parent())
        .collect::<Vec<_>>();
    texts.into_iter().find_map(|entity| {
        let button = world.get_entity(entity).ok()?;
        if !button.contains::<Button>() || !button.get::<crate::ui_theme::UiButtonEnabled>()?.0 {
            return None;
        }
        let node = button.get::<ComputedNode>()?;
        let transform = button.get::<UiGlobalTransform>()?;
        (node.size().min_element() > 0.).then_some(transform.affine().translation / scale)
    })
}

fn input(world: &mut World) {
    if world.resource::<Probe>().overview_audit {
        return;
    }
    let frame = world.resource::<Probe>().frame;
    let (point, press) = match frame {
        20..=80 => (counter_point(world, true), frame == 40),
        150..=215 => (counter_point(world, false), frame == 180),
        220 => (button_point(world, "Formations"), true),
        260 => (button_point(world, "Members"), true),
        270 => (button_point(world, "Next"), true),
        315 => {
            let label = world.resource::<Probe>().member.and_then(|id| {
                world
                    .resource::<SimulationResource>()
                    .unit(id)
                    .map(|u| u.technical_label().to_owned())
            });
            (label.and_then(|label| button_point(world, &label)), true)
        }
        _ => (None, false),
    };
    if let Some(mut point) = point {
        // Counter rectangles are authored UI pixels; inspector transforms are
        // physical pixels converted above to window logical pixels.
        if matches!(frame, 20..=80 | 150..=215) {
            point *= world.resource::<UiScale>().0;
        }
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window
                .bypass_change_detection()
                .set_cursor_position(Some(point));
        }
        if press {
            world
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(MouseButton::Left);
            eprintln!("Project Echelon automated pointer press: frame={frame}, logical={point:?}");
        }
    } else if press {
        panic!("production input target absent at frame {frame}");
    }
}

fn audit_counts(world: &mut World) {
    let simulation = world.resource::<SimulationResource>();
    let cache = world.resource::<MacroUnitCache>();
    for faction in [FactionId::SideA, FactionId::SideB] {
        let actual = simulation
            .state()
            .units()
            .filter(|u| u.is_on_map() && u.faction() == faction)
            .fold((0, 0), |(bn, hq), unit| match unit.role() {
                UnitRole::Battalion => (bn + 1, hq),
                UnitRole::Headquarters => (bn, hq + 1),
            });
        let cached = cache
            .summaries
            .iter()
            .filter(|(key, _)| key.faction == faction)
            .fold((0, 0), |(bn, hq), (_, summary)| {
                (bn + summary.battalions, hq + summary.headquarters)
            });
        assert_eq!(actual, cached, "all-map unique totals");
        eprintln!(
            "Project Echelon whole-map counts {faction:?}: {} BN + {} HQ; cached totals agree",
            actual.0, actual.1
        );
    }
    let expected = cache
        .summaries
        .keys()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    let mut rendered = std::collections::BTreeSet::new();
    for (key, node, visibility, content) in world
        .query::<(
            &crate::macro_overview_ui::MacroCounter,
            &Node,
            &Visibility,
            &CounterContent,
        )>()
        .iter(world)
    {
        if node.display == Display::None || *visibility == Visibility::Hidden {
            continue;
        }
        assert_eq!(content.symbol, CounterSymbol::ForceTotal);
        assert!(rendered.insert(key.0), "one face per macro/faction");
    }
    assert_eq!(
        rendered, expected,
        "whole-map camera exposes every occupied macro/faction"
    );
    let diagnostics = world.resource::<crate::macro_overview_ui::MacroCounterDiagnostics>();
    let covered = !diagnostics.completely_covered.is_empty();
    eprintln!(
        "Project Echelon macro layout: visible={}, overlapping_pairs={}, completely_covered={:?}",
        diagnostics.visible, diagnostics.overlapping_pairs, diagnostics.completely_covered
    );
    eprintln!("Project Echelon whole-map rendered keys: {rendered:?}");
    if covered {
        world.resource_mut::<Probe>().coverage_problem = true;
    }
}

fn route(world: &mut World) {
    if world.resource::<Probe>().overview_audit {
        overview_audit(world);
        return;
    }
    let frame = world.resource::<Probe>().frame;
    match frame {
        1 => {
            assert!(crate::session::playing_encounter(world));
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            fs::create_dir_all(&world.resource::<Probe>().directory).expect("capture directory");
            let baseline = world.resource::<SimulationResource>().state().clone();
            let hq = baseline
                .units()
                .find(|u| u.role() == UnitRole::Headquarters && u.faction() == FactionId::SideA)
                .expect("real encounter HQ")
                .id();
            let coordinate = ech_core::MicroHexCoord::new(0, -3);
            let center = crate::map_layout::micro_hex_center_xz(coordinate);
            let height = crate::terrain::elevation_to_world_height(
                baseline
                    .map()
                    .get(coordinate)
                    .expect("focus terrain")
                    .elevation(),
            );
            let mut probe = world.resource_mut::<Probe>();
            probe.baseline = Some(baseline);
            probe.hq = Some(hq);
            probe.anchor = Vec3::new(center.x, height, center.y);
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920., 1080.);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.;
            world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
            focus(world, Vec3::ZERO);
            super::zoom(world, 0.9);
        }
        35 => capture(world, "01-hq-small-hover"),
        75 => {
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .single_selected_unit(),
                world.resource::<Probe>().hq
            );
            assert_eq!(
                world.resource::<InspectorState>().focus(),
                InspectorFocus::Unit
            );
            capture(world, "02-selected-hq-inspector");
            let cache = world.resource::<MacroUnitCache>();
            let summaries = cache.summaries.clone();
            let geometry = cache.geometry.clone();
            let generation = cache.generation;
            let micro = world
                .resource::<crate::units::micro_stacks::MicroStackCache>()
                .content_generation;
            let mut probe = world.resource_mut::<Probe>();
            probe.summaries = summaries;
            probe.geometry = geometry;
            probe.macro_generation = generation;
            probe.micro_generation = micro;
        }
        100 => super::zoom(world, 4.),
        130 => {
            audit_counts(world);
            capture(world, "03-whole-map-both-factions");
        }
        210 => {
            let Some(LocalInspection::Macro(key)) =
                world.resource::<InspectorState>().local_inspection()
            else {
                panic!("counter click must open macro inspector");
            };
            assert_eq!(
                world.resource::<InspectorState>().focus(),
                InspectorFocus::Local
            );
            world.resource_mut::<Probe>().inspected = Some(key);
            capture(world, "04-genuine-group-members");
        }
        245 => capture(world, "05-genuine-group-formations"),
        300 => {
            let key = world.resource::<Probe>().inspected.expect("inspected key");
            let members = &world.resource::<MacroUnitCache>().summaries[&key].units;
            let member = *members
                .get(crate::operational_ui::LOCAL_INSPECTOR_PAGE_SIZE)
                .expect("second page genuine group");
            world.resource_mut::<Probe>().member = Some(member);
            capture(world, "06-group-members-next-page");
        }
        350 => {
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .single_selected_unit(),
                world.resource::<Probe>().member
            );
            assert_eq!(
                world.resource::<InspectorState>().focus(),
                InspectorFocus::Unit
            );
            capture(world, "07-member-selected-inspector");
        }
        400 | 460 | 520 => super::zoom(world, 0.9),
        430 | 490 | 550 => super::zoom(world, 4.),
        415 | 475 | 535 => assert!(!world.resource::<Overview>().enabled),
        445 | 505 | 565 => assert!(world.resource::<Overview>().enabled),
        570 => super::zoom(world, 5.),
        600 => {
            audit_counts(world);
            capture(world, "08-repeated-threshold-return");
        }
        640 => focus(world, Vec3::new(1000., 0., 1000.)),
        675 => capture(world, "09-pan-away"),
        700 => focus(world, Vec3::ZERO),
        740 => {
            audit_counts(world);
            capture(world, "10-pan-restored");
        }
        790 => {
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.25;
            world.resource_mut::<Overview>().terrain_only = true;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1280., 800.);
            }
        }
        835 => capture(world, "11-ui125-resized-terrain-only"),
        875 => {
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920., 1080.);
            }
            specimen(world);
        }
        920 => capture(world, "12-labelled-hq-only-production-widget"),
        955 => {
            let simulation = world.resource::<SimulationResource>();
            let probe = world.resource::<Probe>();
            assert!(!probe.coverage_problem, "whole-map totals remain readable");
            assert_eq!(Some(simulation.state()), probe.baseline.as_ref());
            assert_eq!(simulation.clock().elapsed().value(), 0);
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            let cache = world.resource::<MacroUnitCache>();
            assert_eq!(cache.summaries, probe.summaries);
            assert_eq!(cache.geometry, probe.geometry);
            assert_eq!(cache.generation, probe.macro_generation);
            let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
            assert_eq!(micro.content_generation, probe.micro_generation);
            assert_eq!(micro.last_source_visits, 0);
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .single_selected_unit(),
                probe.member
            );
            eprintln!(
                "Project Echelon inspector capture PASS: automated production pointer selection; member paging; both-faction whole-map reconciliation; six automatic threshold crossings; pan/resize/UI scale; immutable authoritative state, membership, canonical anchors and selection; zero camera source visits. No manual OS pointer test claimed."
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

/// The ordinary V3 sandbox supplies its existing larger force and actual
/// occupied areas. This branch does not insert, move or relabel any unit.
fn overview_audit(world: &mut World) {
    match world.resource::<Probe>().frame {
        1 => {
            assert!(
                !crate::session::playing_encounter(world),
                "use --scenario=italy-v3"
            );
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            fs::create_dir_all(&world.resource::<Probe>().directory).expect("audit directory");
            let baseline = world.resource::<SimulationResource>().state().clone();
            let coordinate = ech_core::MicroHexCoord::new(0, -3);
            let center = crate::map_layout::micro_hex_center_xz(coordinate);
            let height = crate::terrain::elevation_to_world_height(
                baseline
                    .map()
                    .get(coordinate)
                    .expect("V3 focus terrain")
                    .elevation(),
            );
            let selected = world
                .resource::<crate::selection::MapSelection>()
                .selected_unit();
            let mut probe = world.resource_mut::<Probe>();
            probe.anchor = Vec3::new(center.x, height, center.y);
            probe.baseline = Some(baseline);
            probe.member = selected;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920., 1080.);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.;
            world.resource_mut::<Overview>().view_override = ViewOverride::Auto;
            focus(world, Vec3::ZERO);
            super::zoom(world, 4.);
            eprintln!(
                "Project Echelon ordinary V3 whole-map audit: unchanged existing scenario forces; no encounter fixture or commands"
            );
        }
        45 => {
            let cache = world.resource::<MacroUnitCache>();
            let summaries = cache.summaries.clone();
            let geometry = cache.geometry.clone();
            let generation = cache.generation;
            let micro = world
                .resource::<crate::units::micro_stacks::MicroStackCache>()
                .content_generation;
            let mut probe = world.resource_mut::<Probe>();
            probe.summaries = summaries;
            probe.geometry = geometry;
            probe.macro_generation = generation;
            probe.micro_generation = micro;
            audit_counts(world);
            capture(world, "01-ordinary-v3-whole-map-scale4");
        }
        100 => super::zoom(world, 5.),
        145 => {
            audit_counts(world);
            capture(world, "02-ordinary-v3-whole-map-scale5");
        }
        200 => {
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.25;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1280., 800.);
            }
        }
        245 => {
            audit_counts(world);
            capture(world, "03-ordinary-v3-ui125-resized");
        }
        300 => {
            let probe = world.resource::<Probe>();
            assert_eq!(
                Some(world.resource::<SimulationResource>().state()),
                probe.baseline.as_ref()
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            let cache = world.resource::<MacroUnitCache>();
            assert_eq!(cache.summaries, probe.summaries);
            assert_eq!(cache.geometry, probe.geometry);
            assert_eq!(cache.generation, probe.macro_generation);
            let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
            assert_eq!(micro.content_generation, probe.micro_generation);
            assert_eq!(micro.last_source_visits, 0);
            assert_eq!(
                world
                    .resource::<crate::selection::MapSelection>()
                    .selected_unit(),
                probe.member
            );
            assert!(
                !probe.coverage_problem,
                "ordinary V3 has completely covered totals; inspect saved screenshots and diagnostics"
            );
            eprintln!(
                "Project Echelon ordinary V3 audit PASS: all known battalions and HQs reconcile with all visible macro/faction totals; scales4/5 and UI125 resize; zero complete coverage; immutable authoritative state, membership, anchors and selection; zero camera source visits"
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}

fn specimen(world: &mut World) {
    let mut commands = world.commands();
    commands.spawn((
        Node { position_type: PositionType::Absolute, left: px(450.), top: px(350.), width: px(720.), height: px(190.), padding: UiRect::all(px(16.)), ..default() },
        BackgroundColor(Color::srgb(0.04, 0.06, 0.08)), GlobalZIndex(20_000),
        Text::new("PRESENTATION FIXTURE | Actual production total widget\nHQ-only area: zero combat battalions, two physical HQs.\nNo gameplay IDs, units, commands or map membership added."),
        TextFont { font_size: FontSize::Px(16.), ..default() }, TextColor(Color::WHITE),
    ));
    for (column, faction) in [FactionId::SideA, FactionId::SideB].into_iter().enumerate() {
        let key = MacroKey {
            macro_id: MacroId::Imported(0),
            faction,
        };
        let summary = MacroSummary {
            headquarters: 2,
            ..default()
        };
        let content = crate::macro_overview_ui::total_content(key, &summary);
        let entity = spawn_counter(&mut commands, FORCE_TOTAL_SIZE);
        commands.entity(entity).insert((
            Node {
                display: Display::Flex,
                position_type: PositionType::Absolute,
                left: px(480. + column as f32 * 220.),
                top: px(465.),
                width: px(FORCE_TOTAL_SIZE.x),
                height: px(FORCE_TOTAL_SIZE.y),
                ..default()
            },
            content,
            Visibility::Inherited,
            GlobalZIndex(20_001),
        ));
    }
}
