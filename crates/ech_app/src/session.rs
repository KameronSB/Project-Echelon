//! Small Menu -> Loading -> Playing lifecycle; session caches reset at one boundary.
use crate::{simulation::SimulationResource, ui_theme::OperationalUiTheme};
use bevy::{
    app::AppExit,
    ecs::{
        schedule::{ScheduleConfigs, ScheduleLabel},
        system::ScheduleSystem,
    },
    prelude::*,
};
use ech_core::imported_map::ImportedMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Scenario {
    Original,
    Italy,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    Menu,
    Loading(Scenario, u8),
    Playing,
    Confirm,
}
#[derive(Resource)]
pub(crate) struct Session {
    phase: Phase,
    error: Option<String>,
    dirty: bool,
    direct: bool,
}
#[derive(Resource, Default)]
struct Resets(Vec<fn(&mut World)>);
#[derive(ScheduleLabel, Clone, Debug, Hash, PartialEq, Eq)]
pub(crate) struct SessionSetup;
#[derive(Component)]
struct Persistent;
#[derive(Component)]
struct MenuRoot;
#[derive(Component)]
struct MenuCamera;
#[derive(Component, Clone, Copy, PartialEq)]
enum Action {
    Start(Scenario),
    Quit,
    Return,
    Discard,
    Cancel,
    Overview,
    TerrainOnly,
}
#[derive(Resource, Default)]
pub(crate) struct ImportedTerrain(pub(crate) Option<ImportedMap>);

pub(crate) fn playing(session: Option<Res<Session>>) -> bool {
    session.is_none_or(|s| s.phase == Phase::Playing)
}
/// Tests without a Session retain ordinary Bevy Startup and always-on systems.
pub(crate) trait SessionAppExt {
    fn init_session_resource<R: Resource + FromWorld>(&mut self) -> &mut Self;
    fn session_asset<R: Resource>(&mut self) -> &mut Self;
    fn add_session_systems<M>(
        &mut self,
        schedule: impl ScheduleLabel,
        systems: impl IntoScheduleConfigs<ScheduleSystem, M>,
    ) -> &mut Self;
}
impl SessionAppExt for App {
    fn session_asset<R: Resource>(&mut self) -> &mut Self {
        if let Some(mut resets) = self.world_mut().get_resource_mut::<Resets>() {
            resets.0.push(|world| {
                world.remove_resource::<R>();
            });
        }
        self
    }

    fn init_session_resource<R: Resource + FromWorld>(&mut self) -> &mut Self {
        self.init_resource::<R>();
        if let Some(mut resets) = self.world_mut().get_resource_mut::<Resets>() {
            resets.0.push(|world| {
                world.remove_resource::<R>();
                world.init_resource::<R>();
            });
        }
        self
    }
    fn add_session_systems<M>(
        &mut self,
        schedule: impl ScheduleLabel,
        systems: impl IntoScheduleConfigs<ScheduleSystem, M>,
    ) -> &mut Self {
        let systems: ScheduleConfigs<ScheduleSystem> = systems.into_configs();
        if self.world().contains_resource::<Session>() && schedule.intern() == Startup.intern() {
            self.add_systems(SessionSetup, systems)
        } else {
            self.add_systems(schedule, systems.run_if(playing))
        }
    }
}
pub(crate) struct SessionPlugin;
impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        let probe = std::env::vars_os().any(|(k, _)| {
            let key = k.to_string_lossy();
            key != "ECH_SCENARIO_PROBE"
                && key.starts_with("ECH_")
                && (key.ends_with("_PROBE") || key == "ECH_BATTLE_DEMO")
        });
        let choice =
            std::env::args().find_map(|a| a.strip_prefix("--scenario=").map(str::to_owned));
        let direct = probe || choice.as_deref() == Some("original");
        let phase = if direct {
            Phase::Playing
        } else if choice.as_deref() == Some("italy") {
            Phase::Loading(Scenario::Italy, 0)
        } else {
            Phase::Menu
        };
        app.insert_resource(Session {
            phase,
            error: None,
            dirty: true,
            direct,
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_schedule(SessionSetup)
        .add_systems(Startup, start)
        .add_systems(
            PreUpdate,
            interact
                .after(bevy::ui::UiSystems::Focus)
                .after(crate::ui_theme::route_ui_input)
                .before(crate::clock::AuthoritativeFrameBoundary),
        )
        .add_systems(Update, (button_surfaces, refresh_view_labels))
        .add_systems(Last, transition)
        .add_plugins(crate::overview::OverviewPlugin);
        if std::env::var_os("ECH_SCENARIO_PROBE").is_some() {
            app.insert_resource(bevy::winit::WinitSettings::continuous())
                .init_resource::<NativeProbe>()
                .add_systems(Last, native_probe.after(transition));
        }
    }
}

fn refresh_view_labels(
    view: Res<crate::overview::Overview>,
    buttons: Query<(&Action, &Children)>,
    mut texts: Query<&mut Text>,
) {
    if !view.is_changed() {
        return;
    }
    for (action, children) in &buttons {
        let label = match action {
            Action::Overview => view.label().to_owned(),
            Action::TerrainOnly => format!(
                "Terrain only: {}",
                if view.terrain_only { "on" } else { "off" }
            ),
            _ => continue,
        };
        for child in children {
            if let Ok(mut text) = texts.get_mut(*child) {
                text.0.clone_from(&label);
            }
        }
    }
}
fn start(world: &mut World) {
    eprintln!(
        "Project Echelon session startup: {:?}",
        world.resource::<Session>().phase
    );
    world.spawn((
        Camera2d,
        Camera {
            is_active: !world.resource::<Session>().direct,
            order: 10,
            ..default()
        },
        Persistent,
        MenuCamera,
    ));
    if world.resource::<Session>().direct {
        world.run_schedule(SessionSetup);
    }
    rebuild_ui(world);
}
fn clear_battle(world: &mut World) {
    eprintln!("Project Echelon: discarding session entities and caches");
    // Only app-owned roots are spawned outside the window/menu. Descendants despawn recursively.
    let roots = world
        .query_filtered::<Entity, (
            Without<Window>,
            Without<Persistent>,
            Without<ChildOf>,
            Or<(With<Node>, With<Transform>)>,
        )>()
        .iter(world)
        .collect::<Vec<_>>();
    for e in roots {
        let _ = world.despawn(e);
    }
    let callbacks = world.resource::<Resets>().0.clone();
    for reset in callbacks {
        reset(world);
    }
    world.insert_resource(ImportedTerrain::default());
    world.insert_resource(SimulationResource::new(ech_sim::GameState::new(
        ech_core::MicroHexMap::new(),
    )));
    // Setup-only assets/resources are replaced by SessionSetup, while handles held by
    // old entities/caches are released. Bevy performs the ordinary asset collection.
    world
        .resource_mut::<crate::ui_theme::UiInputCapture>()
        .reset_session();
}
fn italy_path() -> PathBuf {
    PathBuf::from("assets/scenarios/northern_italy")
}
fn load_scenario(choice: Scenario) -> Result<(SimulationResource, Option<ImportedMap>), String> {
    load_scenario_from(choice, &italy_path())
}
fn load_scenario_from(
    choice: Scenario,
    path: &std::path::Path,
) -> Result<(SimulationResource, Option<ImportedMap>), String> {
    match choice {
        Scenario::Original => Ok((SimulationResource::provisional(), None)),
        Scenario::Italy => {
            let data = ImportedMap::load(path)?;
            let state = ech_sim::build_northern_italy_scenario(data.map.clone())?;
            Ok((SimulationResource::new(state), Some(data)))
        }
    }
}
fn transition(world: &mut World) {
    let phase = world.resource::<Session>().phase;
    if let Phase::Loading(choice, frames) = phase {
        if frames < 2 {
            world.resource_mut::<Session>().phase = Phase::Loading(choice, frames + 1);
        } else {
            finish_load(world, choice, load_scenario(choice));
        }
    }
    if world.resource::<Session>().dirty {
        rebuild_ui(world);
    }
}
fn finish_load(
    world: &mut World,
    choice: Scenario,
    result: Result<(SimulationResource, Option<ImportedMap>), String>,
) {
    clear_battle(world);
    match result {
        Ok((simulation, import)) => {
            world.insert_resource(simulation);
            world.insert_resource(ImportedTerrain(import));
            if choice == Scenario::Italy {
                let mut camera = world.resource_mut::<crate::camera::OperationalCameraSettings>();
                camera.initial_yaw = -std::f32::consts::FRAC_PI_2;
                camera.maximum_zoom_scale = 5.0;
                camera.minimum_camera_height = 4.4;
            }
            world.run_schedule(SessionSetup);
            world.resource_mut::<Session>().phase = Phase::Playing;
            world.resource_mut::<Session>().error = None;
        }
        Err(error) => {
            let mut session = world.resource_mut::<Session>();
            session.phase = Phase::Menu;
            session.error = Some(error);
        }
    }
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<Session>().dirty = true;
}
fn interact(world: &mut World) {
    let mut actions = world
        .query_filtered::<(&Interaction, &Action), Changed<Interaction>>()
        .iter(world)
        .filter_map(|(i, a)| (*i == Interaction::Pressed).then_some(*a))
        .collect::<Vec<_>>();
    let phase = world.resource::<Session>().phase;
    let window_owns_escape = phase == Phase::Playing
        && (world
            .get_resource::<crate::ui_theme::UiInputCapture>()
            .is_some_and(crate::ui_theme::UiInputCapture::keyboard_focused)
            || world
                .get_resource::<crate::combat::CombatPanelState>()
                .is_some_and(|panel| panel.selected().is_some()));
    if world
        .resource::<ButtonInput<KeyCode>>()
        .just_pressed(KeyCode::Escape)
        && !window_owns_escape
    {
        actions.push(if phase == Phase::Playing {
            Action::Return
        } else {
            Action::Cancel
        });
    }
    for action in actions {
        match (phase, action) {
            (Phase::Menu, Action::Start(choice)) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Loading(choice, 0);
                s.error = None;
                s.dirty = true;
            }
            (_, Action::Quit) => {
                world.write_message(AppExit::Success);
            }
            (Phase::Playing, Action::Return) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Confirm;
                s.dirty = true;
            }
            (Phase::Confirm, Action::Cancel) => {
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Playing;
                s.dirty = true;
            }
            (Phase::Confirm, Action::Discard) => {
                clear_battle(world);
                let mut s = world.resource_mut::<Session>();
                s.phase = Phase::Menu;
                s.dirty = true;
            }
            (Phase::Playing, Action::Overview) => {
                world.resource_mut::<crate::overview::Overview>().toggle();
                world.resource_mut::<Session>().dirty = true;
            }
            (Phase::Playing, Action::TerrainOnly) => {
                let mut view = world.resource_mut::<crate::overview::Overview>();
                view.terrain_only = !view.terrain_only;
                world.resource_mut::<Session>().dirty = true;
            }
            _ => {}
        }
    }
    // Menu/confirmation input and the click that dismisses them never reach map commands.
    if phase != Phase::Playing
        || world.resource::<Session>().phase != Phase::Playing
        || world.resource::<Session>().dirty
    {
        world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
        world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    }
}
fn rebuild_ui(world: &mut World) {
    let roots = world
        .query_filtered::<Entity, With<MenuRoot>>()
        .iter(world)
        .collect::<Vec<_>>();
    for root in roots {
        let _ = world.despawn(root);
    }
    let phase = world.resource::<Session>().phase;
    let error = world.resource::<Session>().error.clone();
    let camera = world
        .query_filtered::<(Entity, &mut Camera), With<MenuCamera>>()
        .iter_mut(world)
        .map(|(e, mut c)| {
            c.is_active = phase != Phase::Playing;
            e
        })
        .next();
    let theme = world.resource::<OperationalUiTheme>().clone();
    let playing = phase == Phase::Playing;
    let mut node = Node {
        position_type: PositionType::Absolute,
        flex_direction: FlexDirection::Column,
        row_gap: px(14),
        padding: UiRect::all(px(26)),
        ..default()
    };
    if playing {
        node.right = px(416);
        node.top = px(12);
        node.padding = UiRect::all(px(8));
        node.row_gap = px(6);
    } else {
        node.width = percent(100);
        node.height = percent(100);
        node.align_items = AlignItems::Center;
        node.justify_content = JustifyContent::Center;
    }
    let root = world
        .spawn((
            node,
            BackgroundColor(theme.panel_background),
            GlobalZIndex(1000),
            Persistent,
            MenuRoot,
            crate::ui_theme::UiPointerSurface,
        ))
        .id();
    if !playing && let Some(camera) = camera {
        world.entity_mut(root).insert(UiTargetCamera(camera));
    }
    let font = world.resource::<crate::oob_panel::BrowserFont>().0.clone();
    let mut add_text = |text: String, size: f32| {
        let e = world
            .spawn((
                Text::new(text),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(size),
                    ..default()
                },
                TextColor(theme.text),
                Node {
                    max_width: px(660),
                    ..default()
                },
            ))
            .id();
        world.entity_mut(root).add_child(e);
    };
    if !playing {
        add_text("PROJECT ECHELON".into(), 32.0);
    }
    let mut buttons = Vec::new();
    match phase {
        Phase::Menu => {
            add_text("Choose a scenario".into(), 18.0);
            if let Some(error) = error {
                add_text(
                    format!(
                        "Could not load Northern Italy.\n{error}\nRestore the assets and try again, or choose another scenario."
                    ),
                    14.0,
                );
            }
            buttons.push((
                "Original Test Scenario\nSynthetic regression map · independent formations"
                    .to_owned(),
                Action::Start(Scenario::Original),
            ));
            buttons.push(("Northern Italy — Experimental\nV2 hybrid terrain + fitted river edges · local battle\nNot verified for 1935".to_owned(),Action::Start(Scenario::Italy)));
            buttons.push(("Quit".into(), Action::Quit));
        }
        Phase::Loading(..) => add_text(
            "Loading scenario… validating terrain and preparing formations.".into(),
            18.0,
        ),
        Phase::Confirm => {
            add_text(
                "Return to Menu? The current battle will be discarded.".into(),
                18.0,
            );
            buttons.push(("Discard battle and return".into(), Action::Discard));
            buttons.push(("Continue battle".into(), Action::Cancel));
        }
        Phase::Playing => {
            buttons.push(("Return to Menu [Esc]".into(), Action::Return));
            let view = world.resource::<crate::overview::Overview>();
            buttons.push((view.label().into(), Action::Overview));
            buttons.push((
                format!(
                    "Terrain only: {}",
                    if view.terrain_only { "on" } else { "off" }
                ),
                Action::TerrainOnly,
            ));
        }
    }
    for (label, action) in buttons {
        let button = world
            .spawn((
                Button,
                crate::ui_theme::UiButtonEnabled(true),
                action,
                Node {
                    width: px(if playing { 222.0 } else { 640.0 }),
                    max_width: percent(95),
                    padding: UiRect::all(px(14)),
                    ..default()
                },
                BackgroundColor(theme.button_normal),
                crate::ui_theme::UiPointerSurface,
            ))
            .id();
        let text = world
            .spawn((
                Text::new(label),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(if playing { 14.0 } else { 18.0 }),
                    ..default()
                },
                TextColor(theme.text),
            ))
            .id();
        world.entity_mut(button).add_child(text);
        world.entity_mut(root).add_child(button);
    }
    world.resource_mut::<Session>().dirty = false;
}

pub(crate) fn starts_in_menu(app: &App) -> bool {
    app.world()
        .get_resource::<Session>()
        .is_some_and(|s| !s.direct)
}

#[derive(Resource, Default)]
struct NativeProbe {
    frame: u32,
    baseline: Option<ech_sim::GameState>,
}
fn native_probe(world: &mut World) {
    world.resource_mut::<NativeProbe>().frame += 1;
    let frame = world.resource::<NativeProbe>().frame;
    let action = match frame {
        60 => Some(Action::Start(Scenario::Original)),
        140 | 460 => Some(Action::Return),
        160 | 480 => Some(Action::Discard),
        210 => Some(Action::Start(Scenario::Italy)),
        290 | 350 => Some(Action::Overview),
        510 => Some(Action::Start(Scenario::Original)),
        600 => {
            world.write_message(AppExit::Success);
            None
        }
        _ => None,
    };
    if let Some(action) = action {
        let button = world
            .query::<(Entity, &Action)>()
            .iter(world)
            .find_map(|(e, a)| (*a == action).then_some(e))
            .expect("native probe button exists");
        world.entity_mut(button).insert(Interaction::Pressed);
        // Exercise the production interaction handler while the synthetic press is retained.
        interact(world);
        if let Ok(mut button) = world.get_entity_mut(button) {
            button.insert(Interaction::None);
        }
    }
    if matches!(frame, 120 | 270 | 570) {
        let sim = world.resource::<SimulationResource>();
        assert_eq!(sim.clock().elapsed(), ech_sim::SimTick::ZERO);
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        assert!(
            world
                .resource::<crate::simulation::CommandQueue>()
                .is_empty()
        );
        assert_eq!(
            sim.state().map().len(),
            if frame == 270 { 2230 } else { 331 }
        );
        assert!(
            world
                .resource::<crate::selection::MapSelection>()
                .selected()
                .is_none()
        );
        if frame != 270 {
            assert_eq!(sim.state(), SimulationResource::provisional().state());
        }
        if frame != 270 {
            assert_eq!(
                world
                    .query_filtered::<Entity, With<crate::rivers::RiverOverlay>>()
                    .iter(world)
                    .count(),
                0
            );
        }
        if frame == 270 {
            let terrain = world.resource::<ImportedTerrain>().0.as_ref().unwrap();
            assert_eq!(terrain.metadata["format"], "ECHMAP02");
            assert_eq!(terrain.macros.len(), 16);
            assert_eq!(terrain.rivers.edges.len(), 1042);
            assert!(terrain.rivers.warning.is_none());
            assert_eq!(
                world
                    .query_filtered::<Entity, With<crate::rivers::RiverOverlay>>()
                    .iter(world)
                    .count(),
                1
            );
            world.resource_mut::<NativeProbe>().baseline =
                Some(world.resource::<SimulationResource>().state().clone());
        }
    }
    if frame == 280 {
        world
            .resource_mut::<crate::selection::MapSelection>()
            .set_selected(Some(ech_core::MicroHexCoord::new(0, 0)));
    }
    if frame == 340 {
        assert!(
            world
                .query_filtered::<&Visibility, With<crate::overview::MacroBoundary>>()
                .iter(world)
                .all(|v| *v == Visibility::Visible)
        );
        assert!(world.resource::<crate::overview::Overview>().enabled);
        assert_eq!(
            world.resource::<SimulationResource>().state(),
            world.resource::<NativeProbe>().baseline.as_ref().unwrap()
        );
    }
    if frame == 370 {
        for _ in 0..400 {
            world
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
        }
        let position = world
            .resource::<SimulationResource>()
            .unit(ech_sim::UnitId::new(1001))
            .unwrap()
            .position();
        world
            .resource_mut::<crate::selection::MapSelection>()
            .set_selected(Some(position));
        let line = world
            .resource::<SimulationResource>()
            .state()
            .front_line_orders()
            .next()
            .unwrap()
            .id();
        world
            .resource_mut::<crate::frontline::FrontLineToolState>()
            .select_order(Some(line));
    }
    let name = match frame {
        30 => Some("01-menu"),
        120 => Some("02-original"),
        180 => Some("03-returned-menu"),
        270 => Some("04-italy-local"),
        330 => Some("05-italy-overview"),
        430 => Some("06-italy-deployed"),
        570 => Some("07-original-fresh"),
        _ => None,
    };
    if let Some(name) = name {
        use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
        let directory = std::path::Path::new("target/scenario-menu-v2");
        std::fs::create_dir_all(directory).unwrap();
        let path = directory.join(format!("{name}.ppm"));
        world
            .spawn(Screenshot::primary_window())
            .observe(move |event: On<ScreenshotCaptured>| {
                let image = event.image.clone().try_into_dynamic().unwrap().to_rgb8();
                let mut bytes =
                    format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
                bytes.extend_from_slice(image.as_raw());
                std::fs::write(&path, bytes).unwrap();
            });
        let zoom = world
            .query_filtered::<&Projection, With<Camera3d>>()
            .iter(world)
            .find_map(|p| match p {
                Projection::Orthographic(p) => Some(p.scale),
                _ => None,
            });
        eprintln!(
            "Project Echelon scenario probe: {name}, zoom={zoom:?}, phase={:?}, tick={}",
            world.resource::<Session>().phase,
            world
                .resource::<SimulationResource>()
                .clock()
                .elapsed()
                .value()
        );
    }
}

fn button_surfaces(
    theme: Res<OperationalUiTheme>,
    mut buttons: Query<(&Interaction, &mut BackgroundColor), With<Action>>,
) {
    for (interaction, mut color) in &mut buttons {
        color.0 = theme.button_color(*interaction, true, false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn escape_owned_by_battle_does_not_open_session_confirmation() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Playing,
            error: None,
            dirty: false,
            direct: true,
        })
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<crate::combat::CombatPanelState>();
        app.world_mut()
            .resource_mut::<crate::combat::CombatPanelState>()
            .select(ech_sim::CombatId::new(999));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        interact(app.world_mut());
        assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
        assert!(
            app.world()
                .resource::<ButtonInput<KeyCode>>()
                .just_pressed(KeyCode::Escape),
            "battle handler still receives the key"
        );
        app.world_mut()
            .resource_mut::<crate::combat::CombatPanelState>()
            .close();
        interact(app.world_mut());
        assert_eq!(app.world().resource::<Session>().phase, Phase::Confirm);
    }

    #[derive(Resource, Default)]
    struct Sentinel(u32);
    #[test]
    fn session_switches_clear_entities_resources_selection_queue_and_clock() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Menu,
            error: None,
            dirty: false,
            direct: false,
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<crate::ui_theme::UiInputCapture>();
        app.init_session_resource::<Sentinel>()
            .init_session_resource::<crate::clock::ClockControl>()
            .init_session_resource::<crate::selection::MapSelection>()
            .init_session_resource::<crate::simulation::CommandQueue>();
        for choice in [Scenario::Original, Scenario::Italy, Scenario::Original] {
            let (simulation, import) = load_scenario_from(
                choice,
                &std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets/scenarios/northern_italy"),
            )
            .unwrap();
            assert_eq!(simulation.clock().elapsed(), ech_sim::SimTick::ZERO);
            app.insert_resource(simulation)
                .insert_resource(ImportedTerrain(import));
            app.world_mut().resource_mut::<Sentinel>().0 = 99;
            app.world_mut()
                .resource_mut::<crate::selection::MapSelection>()
                .set_selected(Some(ech_core::MicroHexCoord::new(0, 0)));
            app.world_mut()
                .resource_mut::<crate::simulation::CommandQueue>()
                .push(ech_sim::GameCommand::IssueAdvanceTo {
                    unit_id: ech_sim::UnitId::new(1001),
                    destination: ech_core::MicroHexCoord::new(0, 0),
                    append: false,
                });
            app.world_mut()
                .resource_mut::<SimulationResource>()
                .advance_one_tick();
            let entity = app.world_mut().spawn(Transform::default()).id();
            clear_battle(app.world_mut());
            assert!(app.world().get_entity(entity).is_err());
            assert_eq!(app.world().resource::<Sentinel>().0, 0);
            assert!(
                app.world()
                    .resource::<crate::selection::MapSelection>()
                    .selected()
                    .is_none()
            );
            assert!(
                app.world()
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            assert!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .map()
                    .is_empty()
            );
            assert!(
                app.world()
                    .resource::<crate::clock::ClockControl>()
                    .is_paused()
            );
        }
    }
    #[test]
    fn missing_and_corrupt_assets_recover_to_menu_then_original() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Loading(Scenario::Italy, 2),
            error: None,
            dirty: false,
            direct: false,
        })
        .init_resource::<Resets>()
        .init_resource::<ImportedTerrain>()
        .init_resource::<crate::ui_theme::UiInputCapture>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_schedule(SessionSetup);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/scenario-corrupt-test");
        std::fs::create_dir_all(&root).unwrap();
        for name in [
            "northern_italy.echmap",
            "northern_italy_metadata.json",
            "northern_italy_macrohexes.geojson",
        ] {
            std::fs::write(root.join(name), b"{}").unwrap();
        }
        for path in [root.join("missing"), root] {
            finish_load(
                app.world_mut(),
                Scenario::Italy,
                load_scenario_from(Scenario::Italy, &path),
            );
            assert_eq!(app.world().resource::<Session>().phase, Phase::Menu);
            assert!(app.world().resource::<Session>().error.is_some());
            assert!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .map()
                    .is_empty()
            );
            finish_load(
                app.world_mut(),
                Scenario::Original,
                load_scenario(Scenario::Original),
            );
            assert_eq!(app.world().resource::<Session>().phase, Phase::Playing);
            assert_eq!(
                app.world()
                    .resource::<SimulationResource>()
                    .state()
                    .map()
                    .len(),
                331
            );
        }
    }
    #[test]
    fn menu_and_loading_do_not_run_game_systems() {
        let mut app = App::new();
        app.insert_resource(Session {
            phase: Phase::Menu,
            error: None,
            dirty: false,
            direct: false,
        })
        .init_resource::<Sentinel>();
        app.add_session_systems(Update, |mut s: ResMut<Sentinel>| s.0 += 1);
        app.update();
        assert_eq!(app.world().resource::<Sentinel>().0, 0);
        app.world_mut().resource_mut::<Session>().phase = Phase::Loading(Scenario::Italy, 0);
        app.update();
        assert_eq!(app.world().resource::<Sentinel>().0, 0);
        app.world_mut().resource_mut::<Session>().phase = Phase::Playing;
        app.update();
        assert_eq!(app.world().resource::<Sentinel>().0, 1);
    }
}
