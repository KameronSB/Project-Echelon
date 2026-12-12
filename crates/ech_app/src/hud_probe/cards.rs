//! A legal queued Army fixture followed by production card paging and picking.
//! Fixture admission is separate from passive presentation measurements.
use super::*;
use crate::hud::{HudLayout, HudPanel};
use ech_sim::{FactionId, FormationId, FormationKind, GameCommand, GameState};

#[derive(Resource)]
struct Cards {
    directory: PathBuf,
    frame: u32,
    phase: u32,
    age: u32,
    click: Option<Vec2>,
    release: Option<Vec2>,
    parents: Vec<(FormationId, Option<FormationId>)>,
    formations: Vec<(FormationId, String)>,
    baseline: Option<GameState>,
    checks: String,
}

pub(super) fn install(app: &mut App) {
    let Some(directory) = std::env::var_os("ECH_HUD_CARDS_CAPTURE") else {
        return;
    };
    assert!(std::env::var_os("ECH_HUD_CAPTURE").is_none());
    assert!(std::env::var_os("ECH_HUD_FLOW_CAPTURE").is_none());
    app.insert_resource(Cards {
        directory: directory.into(), frame: 0, phase: 0, age: 0, click: None, release: None,
        parents: Vec::new(), formations: Vec::new(), baseline: None,
        checks: "Project Echelon commander shelf\nFixture: one legal queued FormArmy command creates one Army and two Corps, retaining administrative parents.\nFramework pointer press/release at 1280x720 (scale 1.25) and 1920x1080 (scale 1), dock 320. No manual OS input.\n".into(),
    }).insert_resource(bevy::winit::WinitSettings::continuous())
      .add_systems(First, begin)
      .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus).before(crate::ui_theme::route_ui_input))
      .add_systems(Last, route);
}
fn begin(mut probe: ResMut<Cards>) {
    probe.frame += 1;
    probe.age += 1;
}
fn input(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    let mut probe = world.resource_mut::<Cards>();
    let click = probe.click.take();
    let release = probe.release.take();
    probe.release = click;
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(click.or(release));
    }
    let mut mouse = world.resource_mut::<ButtonInput<MouseButton>>();
    mouse.clear();
    if click.is_some() {
        mouse.press(MouseButton::Left);
    } else if release.is_some() {
        mouse.release(MouseButton::Left);
    }
}
fn advance(world: &mut World) {
    let mut probe = world.resource_mut::<Cards>();
    probe.phase += 1;
    probe.age = 0;
}
fn click(world: &mut World, entity: Entity) {
    assert!(
        rendered_entity(world, entity),
        "full card/navigation rectangle visible and unclipped"
    );
    let point = world
        .get::<UiGlobalTransform>(entity)
        .expect("rendered button transform")
        .affine()
        .translation;
    let window_scale = world
        .query::<&Window>()
        .single(world)
        .expect("one evidence window")
        .scale_factor();
    world.resource_mut::<Cards>().click = Some(point / window_scale);
    advance(world);
}
fn card(world: &mut World, index: usize) -> Entity {
    let label = world.resource::<Cards>().formations[index].1.clone();
    let name = format!("{label} command card");
    let entity = world
        .query_filtered::<(Entity, &Name), With<Button>>()
        .iter(world)
        .find_map(|(entity, label)| (label.as_str() == name).then_some(entity))
        .expect("requested stable formation's rendered command card");
    assert!(rendered_entity(world, entity));
    // Checking the outside rectangle alone misses a clipped final status or
    // shortage marker. Compare actual shaped text and button in physical px.
    let button = world.get::<ComputedNode>(entity).unwrap();
    let right = world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .affine()
        .translation
        .x
        + button.size().x * 0.5;
    let height = button.size().y;
    let bottom = world
        .get::<UiGlobalTransform>(entity)
        .unwrap()
        .affine()
        .translation
        .y
        + height * 0.5;
    let mut count = 0;
    for (parent, node, transform, text) in world
        .query::<(
            &ChildOf,
            &ComputedNode,
            &UiGlobalTransform,
            &bevy::text::TextLayoutInfo,
        )>()
        .iter(world)
    {
        if parent.parent() != entity {
            continue;
        }
        count += 1;
        let origin = transform.affine().translation - node.size() * 0.5;
        assert!(
            origin.x + text.size.x <= right + 0.5 && origin.y + text.size.y <= bottom + 0.5,
            "{name} text {:?} exceeds available {} x {}",
            text.size,
            right - origin.x,
            bottom - origin.y
        );
    }
    assert!(
        count >= 7,
        "card must expose title, commander, command scope, state, warnings and two conditions"
    );
    entity
}
fn shelf_control(world: &mut World, label: &str) -> Entity {
    let expected = format!("Commander shelf {label}");
    let entity = world
        .query_filtered::<(Entity, &Name), With<Button>>()
        .iter(world)
        .find_map(|(entity, name)| (name.as_str() == expected).then_some(entity))
        .unwrap_or_else(|| panic!("missing shelf control {label}"));
    assert!(
        rendered_entity(world, entity),
        "clipped shelf control {label}"
    );
    entity
}
fn unchanged(world: &World) {
    let probe = world.resource::<Cards>();
    let baseline = probe.baseline.as_ref().expect("post-admission baseline");
    assert_eq!(world.resource::<SimulationResource>().state(), baseline);
    assert_eq!(
        world
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        baseline.work_diagnostics()
    );
    assert!(
        world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    for (id, parent) in &probe.parents {
        assert_eq!(
            world
                .resource::<SimulationResource>()
                .state()
                .oob()
                .formation(*id)
                .expect("original formation retained")
                .administrative_parent(),
            *parent
        );
    }
}
fn checkpoint(world: &mut World, name: &str) {
    unchanged(world);
    let path = world
        .resource::<Cards>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("card evidence image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("card screenshot");
        });
    world.resource_mut::<Cards>().checks.push_str(&format!("PASS {name}: full rendered card/page controls; exact authority, parents, clock and queue retained\n"));
}
fn route(world: &mut World) {
    let (phase, age, frame) = {
        let probe = world.resource::<Cards>();
        (probe.phase, probe.age, probe.frame)
    };
    assert!(frame < 2500, "bounded card route");
    if phase == 0 {
        if crate::session::menu_visible(world) || age < 50 {
            return;
        }
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window.resizable = false;
            window.resolution.set_scale_factor_override(Some(1.));
            window.resolution.set(1280., 720.);
        }
        world
            .resource_mut::<crate::ui_theme::OperationalUiTheme>()
            .configured_scale = 1.25;
        world.resource_mut::<HudLayout>().set_dock_width(320.);
        // Italy's first Division retains its scenario-owned defensive operation.
        // Use free sources without cancelling or editing that responsibility.
        let formations = [112, 115, 130, 140].map(FormationId::new).to_vec();
        let state = world.resource::<SimulationResource>().state();
        for id in &formations {
            let formation = state.oob().formation(*id).expect("legal source formation");
            assert!(formation.is_active());
            assert!(formation.capabilities().is_independently_commandable());
            assert_eq!(formation.faction(), FactionId::SideA);
            assert!(
                !state
                    .effective_operational_manoeuvre_battalion_ids(*id)
                    .is_empty()
            );
            assert!(!state.formation_has_operational_conflict(*id));
        }
        let parents = formations
            .iter()
            .map(|id| {
                (
                    *id,
                    world
                        .resource::<SimulationResource>()
                        .state()
                        .oob()
                        .formation(*id)
                        .expect("legal source formation")
                        .administrative_parent(),
                )
            })
            .collect();
        world.resource_mut::<Cards>().parents = parents;
        world
            .resource_mut::<crate::simulation::CommandQueue>()
            .push(GameCommand::FormArmy {
                issuing_faction: FactionId::SideA,
                subordinate_formations: formations,
            });
        advance(world);
        return;
    }
    if age < 25 {
        return;
    }
    let (width, height) = if phase >= 10 {
        (1920., 1080.)
    } else {
        (1280., 720.)
    };
    let window = world.query::<&Window>().single(world).unwrap();
    assert_eq!(
        (window.physical_width(), window.physical_height()),
        (width as u32, height as u32),
        "expected evidence viewport at stage {phase}"
    );
    match phase {
        1 => {
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            let state = world.resource::<SimulationResource>().state().clone();
            let formations = state
                .oob()
                .formations()
                .filter(|f| {
                    f.is_runtime_created()
                        && f.faction() == FactionId::SideA
                        && matches!(f.kind(), FormationKind::Army | FormationKind::ArmyCorps)
                })
                .map(|f| (f.id(), f.technical_label().to_owned()))
                .collect::<Vec<_>>();
            assert_eq!(
                formations.len(),
                3,
                "one Army and two Corps legal fixture; admission: {:?}",
                world.resource::<crate::simulation::CommandOutcome>()
            );
            world
                .resource_mut::<crate::operational_ui::FormationSelection>()
                .select(formations[0].0);
            world
                .resource_mut::<crate::operational_ui::InspectorState>()
                .focus_formation();
            let mut probe = world.resource_mut::<Cards>();
            probe.formations = formations;
            probe.baseline = Some(state);
            fs::create_dir_all(&probe.directory).expect("card evidence directory");
            advance(world);
        }
        2 => {
            assert!(
                world
                    .resource::<HudLayout>()
                    .visible(HudPanel::CommandCards)
            );
            card(world, 0);
            card(world, 1);
            shelf_control(world, "+  New Army");
            shelf_control(world, "+  New Corps");
            shelf_control(world, "Organise");
            checkpoint(world, "01-two-cards-and-navigation");
            let next = shelf_control(world, ">");
            click(world, next);
        }
        3 => {
            checkpoint(world, "02-third-formation-page");
            let third = card(world, 2);
            click(world, third);
        }
        4 => {
            unchanged(world);
            let expected = world.resource::<Cards>().formations[2].0;
            assert_eq!(
                world
                    .resource::<crate::operational_ui::FormationSelection>()
                    .selected(),
                Some(expected),
                "actual card picking selects its stable FormationId"
            );
            card(world, 2);
            checkpoint(world, "03-corps-expanded");
            let name = world.resource::<Cards>().formations[0].1.clone();
            let parent = shelf_control(world, &format!("> {name}"));
            click(world, parent);
        }
        5 => {
            let expected = world.resource::<Cards>().formations[0].0;
            assert_eq!(
                world
                    .resource::<crate::operational_ui::FormationSelection>()
                    .selected(),
                Some(expected)
            );
            card(world, 0);
            card(world, 1);
            let hide = shelf_control(world, "Hide");
            click(world, hide);
        }
        6 => {
            checkpoint(world, "04-collapsed");
            let show = shelf_control(world, "Commands");
            click(world, show);
        }
        7 => {
            let expected = world.resource::<Cards>().formations[0].0;
            assert_eq!(
                world
                    .resource::<crate::operational_ui::FormationSelection>()
                    .selected(),
                Some(expected)
            );
            let next = shelf_control(world, ">");
            click(world, next);
        }
        8 => {
            card(world, 2);
            let previous = shelf_control(world, "<");
            click(world, previous);
        }
        9 => {
            card(world, 0);
            card(world, 1);
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920., 1080.);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.;
            advance(world);
        }
        10 => {
            for index in 0..3 {
                card(world, index);
            }
            checkpoint(world, "05-army-and-corps-wide");
            advance(world);
        }
        _ if age > 60 => {
            unchanged(world);
            let probe = world.resource::<Cards>();
            fs::write(probe.directory.join("checks.txt"), &probe.checks).expect("card checks");
            eprintln!(
                "Project Echelon HUD card probe PASS: legal three-card Army/Corps fixture, narrow dock320 paging, actual framework pointer selection of stable FormationId, retained administrative parents and exact post-fixture authority."
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
