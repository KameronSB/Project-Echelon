//! Bounded opt-in route through rendered HUD controls and production handlers.
//! Interaction, wheel and Escape are framework injected, never manual OS input.
use super::*;
use crate::hud::{HudDetails, HudLayout, HudPanel};

#[derive(Resource)]
struct Flow {
    directory: PathBuf,
    frame: u32,
    phase: u32,
    age: u32,
    key: Option<KeyCode>,
    scroll: Option<(Vec2, f32)>,
    baseline: Option<ech_sim::GameState>,
    selected: Option<ech_sim::UnitId>,
    camera: Option<(Entity, Transform, f32)>,
    checks: String,
}

pub(super) fn install(app: &mut App) {
    let Some(directory) = std::env::var_os("ECH_HUD_FLOW_CAPTURE") else {
        return;
    };
    assert!(
        std::env::var_os("ECH_HUD_CAPTURE").is_none(),
        "one HUD evidence route per process"
    );
    app.insert_resource(Flow { directory: directory.into(), frame: 0, phase: 0, age: 0, key: None, scroll: None, baseline: None, selected: None, camera: None,
        checks: "Project Echelon HUD production-handler route\nInput provenance: fully rendered Buttons with framework Interaction, canonical physical selection adapter and framework wheel/Escape; no manual OS input.\n".into() })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_systems(First, begin)
        .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus))
        .add_systems(Last, route);
}

fn begin(mut flow: ResMut<Flow>) {
    flow.frame += 1;
    flow.age += 1;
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
    for mut interaction in world.query::<&mut Interaction>().iter_mut(world) {
        if *interaction == Interaction::Pressed {
            *interaction = Interaction::None;
        }
    }
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.bypass_change_detection().set_cursor_position(None);
    }
    if let Some(key) = world.resource_mut::<Flow>().key.take() {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
    }
    if let Some((point, lines)) = world.resource_mut::<Flow>().scroll.take() {
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window
                .bypass_change_detection()
                .set_cursor_position(Some(point));
        }
        world
            .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
            .delta
            .y = lines;
    }
}

fn select_fixture_unit(world: &mut World) {
    let id = world
        .resource::<SimulationResource>()
        .state()
        .units()
        .find(|unit| {
            unit.faction() == ech_sim::FactionId::SideA
                && unit.role() == ech_sim::UnitRole::Battalion
        })
        .expect("friendly ordinary fixture unit")
        .id();
    world
        .run_system_once(
            move |simulation: Res<SimulationResource>,
                  policy: Res<crate::combat::CombatVisibilityPolicy>,
                  mut selection: ResMut<crate::selection::MapSelection>,
                  mut inspector: ResMut<crate::operational_ui::InspectorState>,
                  mut context: crate::selection::SelectionContext| {
                assert!(context.select_physical_unit(
                    id,
                    &simulation,
                    *policy,
                    &mut selection,
                    &mut inspector,
                    crate::selection::UnitSelectionAction::Replace
                ));
            },
        )
        .expect("canonical physical unit adapter");
    world.resource_mut::<Flow>().selected = Some(id);
}
fn advance(world: &mut World, label: &str) {
    assert!(
        click_hud_button(world, label),
        "fully rendered HUD control {label}"
    );
    let mut flow = world.resource_mut::<Flow>();
    flow.phase += 1;
    flow.age = 0;
}
fn next(world: &mut World) {
    let mut flow = world.resource_mut::<Flow>();
    flow.phase += 1;
    flow.age = 0;
}
fn unchanged(world: &World) {
    let flow = world.resource::<Flow>();
    assert_eq!(
        world.resource::<SimulationResource>().state(),
        flow.baseline.as_ref().expect("HUD baseline")
    );
    assert_eq!(
        world
            .resource::<SimulationResource>()
            .state()
            .work_diagnostics(),
        flow.baseline
            .as_ref()
            .expect("HUD baseline")
            .work_diagnostics(),
        "layout and drawer changes must not invoke authoritative solver work"
    );
    assert_eq!(
        world
            .resource::<crate::selection::MapSelection>()
            .single_selected_unit(),
        flow.selected
    );
    assert!(
        world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert!(
        world
            .resource::<crate::operational_ui::FormationSelection>()
            .is_empty()
    );
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
    let (entity, transform, zoom) = flow.camera.expect("map camera baseline");
    assert_eq!(
        world.get::<Transform>(entity),
        Some(&transform),
        "passive HUD actions must not move the map camera"
    );
    let Some(Projection::Orthographic(projection)) = world.get::<Projection>(entity) else {
        panic!("ordinary operational camera retained");
    };
    assert_eq!(
        projection.scale, zoom,
        "panel wheel scrolling must not zoom the map"
    );
}
fn checkpoint(world: &mut World, label: &str) {
    unchanged(world);
    let directory = world.resource::<Flow>().directory.clone();
    let path = directory.join(format!("{label}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("HUD flow image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("HUD flow screenshot");
        });
    world.resource_mut::<Flow>().checks.push_str(&format!("PASS {label}: authority, physical identity, formation selection, clock and command queue unchanged\n"));
}

fn route(world: &mut World) {
    let (phase, age, frame) = {
        let flow = world.resource::<Flow>();
        (flow.phase, flow.age, flow.frame)
    };
    assert!(frame < 5000, "HUD flow bounded timeout");
    if phase == 0 {
        if crate::session::menu_visible(world) || age < 30 {
            return;
        }
        for mut window in world.query::<&mut Window>().iter_mut(world) {
            window.resizable = false;
            window.resolution.set_scale_factor_override(Some(1.));
            window.resolution.set(1920., 1080.);
        }
        world
            .resource_mut::<crate::ui_theme::OperationalUiTheme>()
            .configured_scale = 1.0;
        select_fixture_unit(world);
        let camera = world
            .query_filtered::<(Entity, &Transform, &Projection), With<Camera3d>>()
            .single(world)
            .ok()
            .and_then(|(entity, transform, projection)| {
                if let Projection::Orthographic(projection) = projection {
                    Some((entity, *transform, projection.scale))
                } else {
                    None
                }
            })
            .expect("ordinary map camera");
        let baseline = world.resource::<SimulationResource>().state().clone();
        let mut flow = world.resource_mut::<Flow>();
        flow.baseline = Some(baseline);
        flow.camera = Some(camera);
        fs::create_dir_all(&flow.directory).expect("HUD flow directory");
        next(world);
        return;
    }
    if age < 25 {
        return;
    }
    match phase {
        1 => {
            assert!(
                !world
                    .resource::<HudLayout>()
                    .visible(HudPanel::DeveloperHeader)
            );
            assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
            assert!(rendered_button(world, "Move").is_some());
            assert!(rendered_button(world, "Attack").is_some());
            checkpoint(world, "01-wide-inspection");
            advance(world, "Terrain");
        }
        2 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Terrain));
            assert!(
                world
                    .resource::<HudLayout>()
                    .visible(HudPanel::TerrainLegend)
            );
            checkpoint(world, "02-terrain-on-demand");
            world.resource_mut::<Flow>().key = Some(KeyCode::F3);
            next(world);
        }
        3 => {
            assert_eq!(
                world.resource::<HudLayout>().details(),
                HudDetails::Developer
            );
            assert!(
                world
                    .resource::<HudLayout>()
                    .visible(HudPanel::WorkDiagnostics)
            );
            checkpoint(world, "03-labelled-developer-work");
            advance(world, "Terrain / GIS");
        }
        4 => {
            assert!(
                world
                    .resource::<HudLayout>()
                    .visible(HudPanel::TerrainDiagnostics)
            );
            checkpoint(world, "04-developer-gis");
            advance(world, "Ownership");
        }
        5 => {
            assert!(
                world
                    .resource::<HudLayout>()
                    .visible(HudPanel::OwnershipDiagnostics)
            );
            checkpoint(world, "05-developer-ownership");
            advance(world, "Inspect");
        }
        6 => {
            assert!(
                !world
                    .resource::<HudLayout>()
                    .visible(HudPanel::DeveloperHeader)
            );
            checkpoint(world, "06-inspection-restored");
            advance(world, "Panels");
        }
        7 => {
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Inspector));
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Oob));
            assert!(world.resource::<HudLayout>().visible(HudPanel::Toolbar));
            let scale = world.resource::<UiScale>().0;
            let point = Vec2::new(100., 300.) * scale;
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window
                    .bypass_change_detection()
                    .set_cursor_position(Some(point));
            }
            world
                .run_system_once(crate::ui_theme::route_ui_input)
                .expect("ordinary UI surface routing");
            assert!(
                !world
                    .resource::<crate::ui_theme::UiInputCapture>()
                    .blocks_map_pointer(),
                "collapsed panels must leave no invisible pointer blocker at the former dock"
            );
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.bypass_change_detection().set_cursor_position(None);
            }
            checkpoint(world, "07-command-dock-collapsed");
            advance(world, "Panels");
        }
        8 => {
            checkpoint(world, "08-command-dock-reopened");
            advance(world, "Menu");
        }
        9 => {
            assert!(rendered_button(world, "Save Game").is_some());
            assert!(rendered_button(world, "Load Game").is_some());
            checkpoint(world, "09-menu-save-load");
            advance(world, "Restore layout");
        }
        10 => {
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Menu));
            checkpoint(world, "10-restored-layout");
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1280., 720.);
            }
            world
                .resource_mut::<crate::ui_theme::OperationalUiTheme>()
                .configured_scale = 1.25;
            next(world);
        }
        11 => {
            advance(world, "Inspect");
        }
        12 => {
            assert!(world.resource::<HudLayout>().narrow());
            assert!(world.resource::<HudLayout>().visible(HudPanel::Inspector));
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Oob));
            if age == 25 {
                assert!(rendered_button(world, "Move").is_some());
                assert!(rendered_button(world, "Attack").is_some());
                checkpoint(world, "11-narrow-inspection");
                let point = world
                    .resource::<HudLayout>()
                    .rect(HudPanel::Toolbar)
                    .expect("visible command scroll area")
                    .center()
                    * world.resource::<UiScale>().0;
                world.resource_mut::<Flow>().scroll = Some((point, -100.));
                return;
            }
            if age < 50 {
                return;
            }
            let halt = rendered_button_geometry(world, "Halt").expect(
                "remaining ordinary command fully visible after production wheel scrolling",
            );
            let selected = world
                .resource::<Flow>()
                .selected
                .expect("selected fixture unit");
            let simulation = world.resource::<SimulationResource>();
            let expected_enabled = simulation
                .state()
                .order(selected)
                .is_some_and(|order| order.status().is_active())
                || simulation
                    .state()
                    .destination_intent(selected)
                    .is_some_and(|intent| intent.status().is_active());
            assert_eq!(
                world
                    .get::<crate::ui_theme::UiButtonEnabled>(halt)
                    .is_none_or(|enabled| enabled.0),
                expected_enabled,
                "Halt eligibility must follow the canonical selected movement/destination state"
            );
            checkpoint(world, "11b-narrow-command-scroll");
            advance(world, "OOB");
        }
        13 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Oob));
            assert!(!world.resource::<HudLayout>().visible(HudPanel::Inspector));
            checkpoint(world, "12-narrow-oob");
            advance(world, "Inspect");
        }
        14 => {
            checkpoint(world, "13-narrow-inspection-returned");
            advance(world, "Menu");
        }
        15 => {
            assert!(rendered_button(world, "Save Game").is_some());
            checkpoint(world, "14-narrow-visible-save-menu");
            let button =
                rendered_button(world, "Save Game").expect("visible normal player Save Game");
            world.entity_mut(button).insert(Interaction::Pressed);
            crate::session::interact(world);
            if let Ok(mut button) = world.get_entity_mut(button) {
                button.insert(Interaction::None);
            }
            next(world);
        }
        16 => {
            assert!(
                world
                    .resource::<crate::save_load::SaveLoad>()
                    .blocks_gameplay()
            );
            checkpoint(world, "15-real-save-dialog");
            world.resource_mut::<Flow>().key = Some(KeyCode::Escape);
            next(world);
        }
        17 => {
            assert!(
                !world
                    .resource::<crate::save_load::SaveLoad>()
                    .blocks_gameplay()
            );
            checkpoint(world, "16-explicit-escape-cancel");
            next(world);
        }
        _ if age > 60 => {
            unchanged(world);
            let flow = world.resource::<Flow>();
            fs::write(flow.directory.join("checks.txt"), &flow.checks).expect("HUD flow checks");
            eprintln!(
                "Project Echelon HUD flow PASS: 17 rendered scenes; visible tabs, developer off/default/on/off, collapse/restore, narrow pane switching and command scrolling, Menu Save/Load, ordinary Save dialog and Escape cancel; passive changes submitted no commands and preserved exact authority. Framework injection; no manual OS input."
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
