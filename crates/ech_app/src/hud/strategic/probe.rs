//! Opt-in renderer and production-handler checks in canonical Northern Italy Free Play.
use super::*;
use crate::{personnel_ui::strategic_probe as commands, save_load, session};
use bevy::app::AppExit;
use std::path::PathBuf;
#[path = "reinforcement_probe.rs"]
mod reinforcement;
#[path = "room_probe.rs"]
mod room;

#[derive(Resource)]
struct Probe {
    path: PathBuf,
    width: u32,
    frame: u32,
    stage: u8,
    hover: Option<StrategicControl>,
    digest: Option<String>,
}

#[derive(Resource, Default)]
struct PointerClick {
    press: Option<Vec2>,
    release: Option<Vec2>,
}

fn inject_click(
    mut click: ResMut<PointerClick>,
    mut windows: Query<&mut Window>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
) {
    let press = click.press.take();
    let release = click.release.take();
    click.release = press;
    for mut window in &mut windows {
        window
            .bypass_change_detection()
            .set_physical_cursor_position(press.or(release).map(|p| p.as_dvec2()));
    }
    mouse.clear();
    if press.is_some() {
        mouse.press(MouseButton::Left);
    } else if release.is_some() {
        mouse.release(MouseButton::Left);
    }
}

fn physical_point(world: &mut World, logical: Vec2) -> Vec2 {
    let window = world.query::<&Window>().single(world).unwrap();
    logical * world.resource::<UiScale>().0 * window.scale_factor()
}

fn click(world: &mut World, button: Entity) {
    assert!(crate::hud_probe::rendered_entity(world, button));
    let point = world.get::<UiGlobalTransform>(button).unwrap().translation;
    world.resource_mut::<PointerClick>().press = Some(point);
}

fn click_independents(world: &mut World) {
    let notification = button(
        world,
        StrategicControl::Notification(NotificationKind::IndependentCommands),
    );
    click(world, notification);
}

fn manage_independents(world: &mut World) {
    assert_eq!(crate::command_tray::probe_open(world), Some(None));
    let point = crate::command_tray::probe_manage(world).expect("tray Manage button");
    world.resource_mut::<PointerClick>().press = Some(physical_point(world, point));
}

pub(super) fn install(app: &mut App) {
    room::install(app);
    reinforcement::install(app);
    let Some(path) = std::env::var_os("ECH_STRATEGIC_CAPTURE") else {
        return;
    };
    assert!(
        std::env::var_os("ECH_SAVE_DIRECTORY").is_some()
            && std::env::var_os("ECH_HUD_PREFS_DIRECTORY").is_some(),
        "use isolated saves and settings for the strategic capture"
    );
    let width = std::env::var("ECH_STRATEGIC_WIDTH")
        .unwrap_or_default()
        .parse()
        .unwrap_or(1280);
    assert!(matches!(width, 1280 | 1920 | 2560));
    let path = PathBuf::from(path);
    std::fs::create_dir_all(&path).expect("capture directory");
    app.insert_resource(Probe {
        path,
        width,
        frame: 0,
        stage: 0,
        hover: None,
        digest: None,
    })
    .init_resource::<PointerClick>()
    .insert_resource(bevy::winit::WinitSettings::continuous())
    .add_systems(
        PreUpdate,
        (inject_click, commands::drag_input)
            .chain()
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input),
    )
    .add_systems(PostUpdate, inject_hover.before(tooltip::update))
    .add_systems(Last, advance);
}

fn inject_hover(probe: Res<Probe>, mut buttons: Query<(&StrategicControl, &mut Interaction)>) {
    if let Some(target) = probe.hover {
        for (key, mut interaction) in &mut buttons {
            interaction.set_if_neq(if *key == target {
                Interaction::Hovered
            } else {
                Interaction::None
            });
        }
    }
}

fn button(world: &mut World, key: StrategicControl) -> Entity {
    let entity = world
        .query::<(Entity, &StrategicControl)>()
        .iter(world)
        .find(|(_, k)| **k == key)
        .unwrap()
        .0;
    assert!(
        crate::hud_probe::rendered_entity(world, entity),
        "fully visible {key:?}"
    );
    entity
}
fn open(world: &mut World, key: StrategicControl) {
    let entity = button(world, key);
    world.entity_mut(entity).insert(Interaction::Pressed);
    super::super::handle_actions(world);
    world.entity_mut(entity).insert(Interaction::None);
}
fn capture(world: &mut World, name: &str) {
    let path = world.resource::<Probe>().path.join(format!("{name}.ppm"));
    crate::hud_probe::save_screenshot(world, path);
}
fn digest(world: &World) -> String {
    ech_sim::FrozenSimulation::capture(world.resource::<SimulationResource>().state())
        .unwrap()
        .canonical_digest()
        .unwrap()
}
fn inspect_tooltip(world: &mut World, expected: &[&str]) {
    let window = world.query::<&Window>().single(world).unwrap();
    let viewport = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    let (v, node, transform) = world
        .query_filtered::<(&Visibility, &ComputedNode, &UiGlobalTransform), With<tooltip::Tooltip>>(
        )
        .single(world)
        .unwrap();
    assert_eq!(*v, Visibility::Visible);
    // Check the rendered tooltip enclosure in physical pixels.
    assert!(crate::ui_clipping::fully_visible(
        node, transform, None, viewport
    ));
    let value = world
        .query_filtered::<&Text, With<tooltip::TooltipText>>()
        .single(world)
        .unwrap();
    for field in expected {
        assert!(value.contains(field), "missing {field} in {value:?}");
    }
}

fn advance(world: &mut World) {
    if session::active_scenario(world) != Some(session::Scenario::ItalyFreePlay) {
        return;
    }
    let (frame, stage, width) = {
        let mut probe = world.resource_mut::<Probe>();
        probe.frame += 1;
        (probe.frame, probe.stage, probe.width)
    };
    assert!(frame < 3000, "strategic capture timed out at stage {stage}");
    if !frame.is_multiple_of(12) {
        return;
    }
    use ResourceKind::*;
    let resource = StrategicControl::Resource;
    let notification = StrategicControl::Notification(NotificationKind::IndependentCommands);
    match stage {
        0 => {
            let mut window = world.query::<&mut Window>().single_mut(world).unwrap();
            window.resizable = false;
            window.resolution.set_scale_factor_override(Some(1.));
            window.resolution.set(width as f32, width as f32 * 9. / 16.);
        }
        1 => {
            let window = world.query::<&Window>().single(world).unwrap();
            assert_eq!(
                (window.physical_width(), window.physical_height()),
                (width, width * 9 / 16)
            );
            for key in ResourceKind::ALL {
                button(world, resource(key));
            }
            button(world, notification);
            let rows = world
                .resource::<Notifications>()
                .get(NotificationKind::IndependentCommands)
                .unwrap();
            assert_eq!(rows.count, 5);
            capture(world, "01-strategic-hud");
            world.resource_mut::<Probe>().hover = Some(resource(Manpower));
        }
        2 => {
            inspect_tooltip(
                world,
                &[
                    "6,700",
                    "4,000",
                    "2,400",
                    "30,850",
                    "Recorded personnel losses",
                ],
            );
            capture(world, "02-manpower");
            world.resource_mut::<Probe>().hover = Some(resource(Deployed));
        }
        3 => {
            inspect_tooltip(world, &["30,850", "Vacancies", "Authorised establishment"]);
            capture(world, "03-deployed");
            world.resource_mut::<Probe>().hover = None;
            open(world, resource(Manpower));
        }
        4 => {
            assert!(world.resource::<HudLayout>().visible(HudPanel::Personnel));
            capture(world, "04-personnel");
            click_independents(world);
        }
        5 => {
            capture(world, "05-independent");
            manage_independents(world);
        }
        6 if !commands::advance(world) => return,
        6 => {
            let sim = world.resource::<SimulationResource>();
            let rows = crate::command_tray::independent_roots(
                sim.state(),
                sim.strategic_country().unwrap(),
                *world.resource::<CombatVisibilityPolicy>(),
            );
            assert_eq!(
                world
                    .resource::<Notifications>()
                    .get(NotificationKind::IndependentCommands)
                    .unwrap()
                    .count,
                rows.len()
            );
            assert!(rows.len() < 5);
            capture(world, "05b-assignment-feedback");
            open(world, resource(Country));
        }
        7 if !commands::switch_to_b(world) => return,
        7 => {}
        8 => {
            let country = world
                .resource::<NationalToolbar>()
                .counter(Country)
                .unwrap();
            assert_eq!(country.value, "Country B");
            assert_eq!(
                world
                    .resource::<Notifications>()
                    .get(NotificationKind::IndependentCommands)
                    .unwrap()
                    .count,
                5
            );
            click_independents(world);
        }
        9 => {
            assert_eq!(crate::command_tray::probe_open(world), Some(None));
            capture(world, "06-country-b");
            let baseline = digest(world);
            world.resource_mut::<Probe>().digest = Some(baseline);
            save_load::open_save(world);
            save_load::probe_enter_save_name(world, "Strategic HUD");
        }
        10 => {
            capture(world, "save");
            save_load::probe_submit_save(world);
        }
        11 if !save_load::probe_saved_notice(world) => return,
        11 => {
            save_load::probe_close_notice(world);
            save_load::open_load(world);
        }
        12 if !save_load::probe_select_named_load(world, "Strategic HUD") => return,
        12 => {}
        13 => {
            capture(world, "load");
            save_load::probe_submit_load(world);
        }
        14 if !save_load::probe_loaded_notice(world) => return,
        14 => {
            save_load::probe_close_notice(world);
        }
        15 => {
            assert_eq!(
                world.resource::<Probe>().digest.as_deref(),
                Some(digest(world).as_str())
            );
            assert_eq!(
                world
                    .resource::<NationalToolbar>()
                    .counter(Country)
                    .unwrap()
                    .value,
                "Country B"
            );
            assert_eq!(
                world
                    .resource::<Notifications>()
                    .get(NotificationKind::IndependentCommands)
                    .unwrap()
                    .count,
                5
            );
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            capture(world, "07-reloaded");
        }
        _ => {
            println!(
                "Project Echelon strategic HUD renderer and handler acceptance passed at width {width}."
            );
            world.write_message(AppExit::Success);
            return;
        }
    }
    world.resource_mut::<Probe>().stage += 1;
}
