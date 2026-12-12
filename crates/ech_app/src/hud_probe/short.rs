//! Short viewport persistence access through production UI and framework input.
//! Uses an isolated directory with six valid fixture files; never confirms save/load.
use super::*;
use bevy::input::{
    ButtonState,
    keyboard::{Key, KeyboardInput},
};

#[derive(Resource)]
struct Short {
    directory: PathBuf,
    frame: u32,
    phase: u32,
    age: u32,
    click: Option<Vec2>,
    wheel: Option<(Vec2, f32)>,
    key: Option<KeyCode>,
    type_name: bool,
    baseline: Option<ech_sim::GameState>,
    checks: String,
}
pub(super) fn install(app: &mut App) {
    let Some(directory) = std::env::var_os("ECH_HUD_SHORT_CAPTURE") else {
        return;
    };
    for variable in [
        "ECH_HUD_CAPTURE",
        "ECH_HUD_FLOW_CAPTURE",
        "ECH_HUD_CARDS_CAPTURE",
    ] {
        assert!(std::env::var_os(variable).is_none());
    }
    assert!(
        std::env::var_os("ECH_SAVE_DIRECTORY").is_some(),
        "isolated six-file library required"
    );
    app.insert_resource(Short {
        directory: directory.into(), frame: 0, phase: 0, age: 0, click: None,
        wheel: None, key: None, type_name: false, baseline: None,
        checks: "Project Echelon short viewport persistence UI\nViewport1280x720, explicit UI scale2.0. Framework cursor/ButtonInput, wheel and KeyboardInput; no manual OS input.\nSix valid saves copied into an isolated ignored fixture library. This access probe edits a name and inspects confirmation, but confirms no save/load; cross-process restoration is measured separately.\n".into(),
    }).insert_resource(bevy::winit::WinitSettings::continuous())
      .add_systems(First, begin)
      .add_systems(PreUpdate, input.after(bevy::input::InputSystems).before(bevy::ui::UiSystems::Focus).before(crate::ui_theme::route_ui_input))
      .add_systems(Last, route);
}
fn begin(mut probe: ResMut<Short>) {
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
    let (click, wheel, key, typing) = {
        let mut probe = world.resource_mut::<Short>();
        let typing = std::mem::take(&mut probe.type_name);
        (
            probe.click.take(),
            probe.wheel.take(),
            probe.key.take(),
            typing,
        )
    };
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window
            .bypass_change_detection()
            .set_cursor_position(click.or(wheel.map(|(point, _)| point)));
    }
    if click.is_some() {
        world
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Left);
    }
    if let Some((_, lines)) = wheel {
        world
            .resource_mut::<bevy::input::mouse::AccumulatedMouseScroll>()
            .delta
            .y = lines;
    }
    if let Some(key) = key {
        world.resource_mut::<ButtonInput<KeyCode>>().press(key);
    }
    if typing {
        let window = world
            .query_filtered::<Entity, With<Window>>()
            .single(world)
            .expect("one evidence window");
        // Real text-event handler edits the field; no access to private SaveLoad.name.
        for _ in 0..48 {
            world.write_message(KeyboardInput {
                key_code: KeyCode::Backspace,
                logical_key: Key::Backspace,
                state: ButtonState::Pressed,
                text: None,
                repeat: false,
                window,
            });
        }
        world.write_message(KeyboardInput {
            key_code: KeyCode::KeyH,
            logical_key: Key::Character("HUD UI2".into()),
            state: ButtonState::Pressed,
            text: Some("HUD UI2".into()),
            repeat: false,
            window,
        });
    }
}
fn next(world: &mut World) {
    let mut probe = world.resource_mut::<Short>();
    probe.phase += 1;
    probe.age = 0;
}
fn click(world: &mut World, entity: Entity) {
    assert!(
        rendered_entity(world, entity),
        "fully rendered ordinary button"
    );
    let point = world
        .get::<UiGlobalTransform>(entity)
        .expect("button transform")
        .affine()
        .translation;
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("one evidence window")
        .scale_factor();
    world.resource_mut::<Short>().click = Some(point / scale);
    next(world);
}
fn click_label(world: &mut World, label: &str) {
    let button =
        rendered_button(world, label).unwrap_or_else(|| panic!("Missing rendered action {label}"));
    click(world, button);
}
fn scroll_point(world: &mut World, title: &str) -> Vec2 {
    let panel = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .find_map(|(text, parent)| {
            (text.as_str() == title
                && world.get::<Button>(parent.parent()).is_none()
                && world
                    .get::<bevy::ui::ScrollPosition>(parent.parent())
                    .is_some())
            .then_some(parent.parent())
        })
        .expect("rendered modal scroll viewport");
    let point = world
        .get::<UiGlobalTransform>(panel)
        .expect("modal transform")
        .affine()
        .translation;
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("evidence window")
        .scale_factor();
    point / scale
}
fn unchanged_game(world: &World) {
    let baseline = world
        .resource::<Short>()
        .baseline
        .as_ref()
        .expect("game baseline");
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
}
fn capture(world: &mut World, name: &str) {
    let path = world
        .resource::<Short>()
        .directory
        .join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("short viewport image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("short viewport screenshot");
        });
    world
        .resource_mut::<Short>()
        .checks
        .push_str(&format!("PASS {name}\n"));
}
fn entries(world: &mut World) -> Vec<Entity> {
    let mut entries = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter_map(|(text, parent)| {
            let entity = parent.parent();
            (text.as_str().contains("    ·    Tick ") && world.get::<Button>(entity).is_some())
                .then(|| {
                    (
                        entity,
                        world
                            .get::<UiGlobalTransform>(entity)
                            .expect("entry transform")
                            .affine()
                            .translation
                            .y,
                    )
                })
        })
        .collect::<Vec<_>>();
    entries.sort_by(|a, b| a.1.total_cmp(&b.1));
    entries.into_iter().map(|(entity, _)| entity).collect()
}
fn route(world: &mut World) {
    let (phase, age, frame) = {
        let probe = world.resource::<Short>();
        (probe.phase, probe.age, probe.frame)
    };
    assert!(frame < 3000, "bounded short viewport route");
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
            .configured_scale = 2.;
        let baseline = world.resource::<SimulationResource>().state().clone();
        let mut probe = world.resource_mut::<Short>();
        probe.baseline = Some(baseline);
        fs::create_dir_all(&probe.directory).expect("short viewport evidence directory");
        next(world);
        return;
    }
    if age < 25 {
        return;
    }
    match phase {
        1 => {
            assert!(click_hud_button(world, "Menu"));
            next(world);
        }
        2 => click_label(world, "Save Game"),
        3 => {
            assert!(
                world
                    .resource::<crate::save_load::SaveLoad>()
                    .blocks_gameplay()
            );
            world.resource_mut::<Short>().type_name = true;
            next(world);
        }
        4 => {
            unchanged_game(world);
            assert!(
                world
                    .query::<&Text>()
                    .iter(world)
                    .any(|text| text.as_str() == "HUD UI2_"),
                "normal text handler produced the named draft"
            );
            capture(world, "01-ui2-named-save-dialog");
            let point = scroll_point(world, "Save Game");
            world.resource_mut::<Short>().wheel = Some((point, -100.));
            next(world);
        }
        5 => {
            unchanged_game(world);
            assert!(rendered_button(world, "Save").is_some());
            assert!(rendered_button(world, "Close [Esc]").is_some());
            capture(world, "02-ui2-save-actions-reachable");
            world.resource_mut::<Short>().key = Some(KeyCode::Escape);
            next(world);
        }
        6 => {
            unchanged_game(world);
            assert!(
                !world
                    .resource::<crate::save_load::SaveLoad>()
                    .blocks_gameplay()
            );
            if age == 25 && rendered_button(world, "Return to Menu [Esc]").is_none() {
                let point = world
                    .resource::<crate::hud::HudLayout>()
                    .rect(crate::hud::HudPanel::Menu)
                    .unwrap()
                    .center()
                    * world.resource::<UiScale>().0;
                world.resource_mut::<Short>().wheel = Some((point, -3.));
                return;
            }
            if age >= 40 {
                click_label(world, "Return to Menu [Esc]");
            }
        }
        7 => {
            assert!(crate::session::menu_visible(world));
            if crate::session::active_scenario(world).is_some() {
                click_label(world, "Discard battle and return");
                world.resource_mut::<Short>().phase = 7;
                return;
            }
            assert!(crate::session::active_scenario(world).is_none());
            assert!(rendered_button(world, "Load Game").is_some());
            capture(world, "03-ui2-main-menu-load-visible");
            click_label(world, "Load Game");
        }
        8 => {
            let found = entries(world);
            if found.len() != 6 {
                return;
            }
            capture(world, "04-ui2-six-entry-load-library");
            let point = scroll_point(world, "Load Game");
            world.resource_mut::<Short>().wheel = Some((point, -100.));
            next(world);
        }
        9 => {
            let found = entries(world);
            assert_eq!(found.len(), 6);
            let last = *found.last().expect("sixth entry");
            assert!(
                rendered_entity(world, last),
                "sixth load entry fully reachable after normal wheel scrolling"
            );
            capture(world, "05-ui2-sixth-save-reachable");
            click(world, last);
        }
        10 => {
            if rendered_button(world, "Load saved game").is_none() {
                let point = scroll_point(world, "Load Game");
                let mut probe = world.resource_mut::<Short>();
                probe.wheel = Some((point, -100.));
                probe.age = 0;
                return;
            }
            assert!(
                rendered_button(world, "Load saved game").is_some(),
                "sixth entry click reached ordinary load confirmation"
            );
            capture(world, "06-ui2-sixth-entry-confirmation");
            world.resource_mut::<Short>().key = Some(KeyCode::Escape);
            next(world);
        }
        11 => {
            assert!(
                !world
                    .resource::<crate::save_load::SaveLoad>()
                    .blocks_gameplay()
            );
            assert!(crate::session::active_scenario(world).is_none());
            capture(world, "07-ui2-explicit-load-cancel");
            next(world);
        }
        _ if age > 60 => {
            let probe = world.resource::<Short>();
            fs::write(probe.directory.join("checks.txt"), &probe.checks)
                .expect("short viewport checks");
            eprintln!(
                "Project Echelon HUD short probe PASS:1280x720/UI2 named Save with production text editing/wheel, visible main-menu Load, six-entry wheel reachability and actual sixth-entry confirmation; explicit cancel, no save/load confirmed. Framework input; no manual OS input."
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
