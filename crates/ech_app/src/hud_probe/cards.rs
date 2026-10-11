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
        directory: directory.into(), frame: 0, phase: 0, age: 0, click: None,
        parents: Vec::new(), formations: Vec::new(), baseline: None,
        checks: "Project Echelon created formation cards\nFixture: one legal queued FormArmy command; production admission creates one Army and two Corps, retaining administrative parents.\nEvidence: framework pointer events over fully rendered cards/navigation at 1280x720, configured scale1.25, dock320; no manual OS input.\n".into(),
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
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseMotion>()
        .delta = Vec2::ZERO;
    world
        .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
        .delta = Vec2::ZERO;
    let click = world.resource_mut::<Cards>().click.take();
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.bypass_change_detection().set_cursor_position(click);
    }
    if click.is_some() {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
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
            assert!(click_hud_button(world, "OOB"));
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
            checkpoint(world, "01-two-cards-and-navigation");
            let next =
                rendered_button(world, "More formations").expect("fully rendered card next page");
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
            assert!(click_hud_button(world, "OOB"));
            advance(world);
        }
        5 => {
            let previous =
                rendered_button(world, "Previous").expect("fully rendered card previous page");
            click(world, previous);
        }
        6 => {
            card(world, 0);
            card(world, 1);
            let expected = world.resource::<Cards>().formations[2].0;
            assert_eq!(
                world
                    .resource::<crate::operational_ui::FormationSelection>()
                    .selected(),
                Some(expected)
            );
            checkpoint(world, "03-previous-page-selection-retained");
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
