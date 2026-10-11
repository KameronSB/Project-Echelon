//! Opt-in same-scene HUD renderer measurements. Framework-injected presentation
//! changes establish rendered evidence, not manual OS input verification.
use std::{fs, path::PathBuf, time::Instant};

use crate::{session::SessionAppExt, simulation::SimulationResource};
use bevy::{
    app::AppExit,
    ecs::system::RunSystemOnce,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

pub(crate) struct HudProbePlugin;

mod cards;
mod flow;
mod short;

#[derive(Resource)]
struct Probe {
    directory: PathBuf,
    frame: u32,
    started: Instant,
    ui_started: Instant,
    ui_ns: u128,
    previous: Instant,
    interval_ns: u128,
    csv: String,
    baseline: Option<ech_sim::GameState>,
    anchor: Vec3,
    selected: Option<ech_sim::UnitId>,
    formation: Option<ech_sim::FormationId>,
}

impl Plugin for HudProbePlugin {
    fn build(&self, app: &mut App) {
        flow::install(app);
        cards::install(app);
        short::install(app);
        let Some(directory) = std::env::var_os("ECH_HUD_CAPTURE") else {
            return;
        };
        let now = Instant::now();
        app.insert_resource(Probe {
            directory: directory.into(), frame: 0, started: now, ui_started: now,
            ui_ns: 0, previous: now, interval_ns: 0,
            csv: "frame,scene,logical_width,logical_height,physical_width,physical_height,window_scale,configured_scale,ui_scale,representation,inter_frame_ns,schedule_wall_ns,postupdate_ui_ns,all_nodes,visible_nodes,visible_buttons,panel_surfaces,map_obstruction_fraction,tick,macro_generation,micro_generation,micro_source_visits\n".into(),
            baseline: None, anchor: Vec3::ZERO, selected: None, formation: None,
        })
        .insert_resource(bevy::winit::WinitSettings::continuous())
        .add_session_systems(First, begin)
        .add_session_systems(PostUpdate, ui_begin.before(crate::selection::SelectionResolved))
        .add_session_systems(PostUpdate, ui_end.after(bevy::ui::UiSystems::Layout))
        .add_session_systems(Last, route)
        .add_systems(PreUpdate, isolate_input
            .after(bevy::input::InputSystems)
            .before(bevy::ui::UiSystems::Focus)
            .before(crate::ui_theme::route_ui_input));
    }
}

/// Evidence routes press only a fully rendered control. The normal HUD handler
/// interprets the action; this helper never manufactures a game command.
pub(crate) fn click_hud_button(world: &mut World, label: &str) -> bool {
    let Some(entity) = rendered_button(world, label) else {
        return false;
    };
    world.entity_mut(entity).insert(Interaction::Pressed);
    crate::hud::handle_actions(world);
    if let Ok(mut button) = world.get_entity_mut(entity) {
        button.insert(Interaction::None);
    }
    true
}

pub(crate) fn rendered_button(world: &mut World, label: &str) -> Option<Entity> {
    button_entities(world, label)
        .into_iter()
        .find(|entity| rendered_entity(world, *entity))
}

fn button_entities(world: &mut World, label: &str) -> Vec<Entity> {
    world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter(|(text, _)| text.as_str() == label)
        .map(|(_, parent)| parent.parent())
        .collect()
}

pub(super) fn rendered_button_geometry(world: &mut World, label: &str) -> Option<Entity> {
    button_entities(world, label)
        .into_iter()
        .find(|entity| rendered_geometry(world, *entity))
}

pub(super) fn rendered_entity(world: &mut World, entity: Entity) -> bool {
    world
        .get::<crate::ui_theme::UiButtonEnabled>(entity)
        .is_none_or(|enabled| enabled.0)
        && rendered_geometry(world, entity)
}

/// Passive visibility proof includes disabled controls; clicking still requires
/// eligibility through `rendered_entity` in addition to these complete bounds.
fn rendered_geometry(world: &mut World, entity: Entity) -> bool {
    let Some(window) = world.query::<&Window>().single(world).ok() else {
        return false;
    };
    let viewport = Vec2::new(
        window.physical_width() as f32,
        window.physical_height() as f32,
    );
    let Ok(button) = world.get_entity(entity) else {
        return false;
    };
    if !button.contains::<Button>()
        || button
            .get::<Visibility>()
            .is_some_and(|visibility| *visibility == Visibility::Hidden)
        || button
            .get::<Node>()
            .is_none_or(|node| node.display == Display::None)
        || button
            .get::<InheritedVisibility>()
            .is_none_or(|visibility| !visibility.get())
    {
        return false;
    }
    let (Some(computed), Some(transform)) = (
        button.get::<ComputedNode>(),
        button.get::<UiGlobalTransform>(),
    ) else {
        return false;
    };
    if computed.size().min_element() <= 0.0 {
        return false;
    }
    let half = computed.size() * 0.5;
    let rect = Rect::from_corners(
        transform.affine().transform_point2(-half),
        transform.affine().transform_point2(half),
    );
    if rect.min.x < 0.0 || rect.min.y < 0.0 || rect.max.x > viewport.x || rect.max.y > viewport.y {
        return false;
    }
    button.get::<bevy::ui::CalculatedClip>().is_none_or(|clip| {
        rect.min.x >= clip.clip.min.x - 0.5
            && rect.min.y >= clip.clip.min.y - 0.5
            && rect.max.x <= clip.clip.max.x + 0.5
            && rect.max.y <= clip.clip.max.y + 0.5
    })
}

fn begin(mut probe: ResMut<Probe>) {
    let now = Instant::now();
    probe.interval_ns = now.duration_since(probe.previous).as_nanos();
    probe.previous = now;
    probe.started = now;
    probe.frame += 1;
}
fn ui_begin(mut probe: ResMut<Probe>) {
    probe.ui_started = Instant::now();
}
fn ui_end(mut probe: ResMut<Probe>) {
    probe.ui_ns = probe.ui_started.elapsed().as_nanos();
}

fn isolate_input(world: &mut World) {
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
}

const SCENE_FRAMES: u32 = 160;
fn configure(world: &mut World, scene: u32) {
    let (width, height, configured) = match scene / 3 {
        0 => (1920., 1080., 1.),
        1 => (1920., 1080., 1.25),
        2 => (1280., 720., 1.),
        _ => (1280., 720., 1.25),
    };
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.resolution.set(width, height);
    }
    world
        .resource_mut::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale = configured;
    let view = match scene % 3 {
        0 => crate::overview::ViewOverride::Micro,
        1 => crate::overview::ViewOverride::Formations,
        _ => crate::overview::ViewOverride::Macro,
    };
    world
        .resource_mut::<crate::overview::Overview>()
        .view_override = view;
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = match scene % 3 {
                0 => 0.9,
                1 => 1.8,
                _ => 4.0,
            };
        }
    }
    let anchor = world.resource::<Probe>().anchor;
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 = Some(anchor);
}

fn route(world: &mut World) {
    let frame = world.resource::<Probe>().frame;
    if frame == 0 {
        return;
    }
    if frame == 1 {
        assert!(world.resource::<crate::clock::ClockControl>().is_paused());
        let context = std::env::var("ECH_HUD_CONTEXT").unwrap_or_else(|_| "unit".to_owned());
        if context == "battle" {
            for _ in 0..55 {
                world
                    .resource_mut::<SimulationResource>()
                    .advance_one_tick();
            }
        }
        let state = world.resource::<SimulationResource>().state().clone();
        let unit = state
            .units()
            .find(|unit| {
                unit.faction() == ech_sim::FactionId::SideA
                    && unit.role() == ech_sim::UnitRole::Battalion
            })
            .expect("friendly fixture battalion");
        let id = unit.id();
        let coordinate = unit.position();
        let centre = crate::map_layout::micro_hex_center_xz(coordinate);
        let height = state.map().get(coordinate).map_or(0.0, |tile| {
            crate::terrain::elevation_to_world_height(tile.elevation())
        });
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
            .expect("canonical physical selection adapter");
        let formation = if context == "formation" {
            let formation = state
                .oob()
                .formations()
                .find(|formation| {
                    formation.faction() == ech_sim::FactionId::SideA
                        && formation.kind() == ech_sim::FormationKind::Division
                })
                .expect("friendly fixture division")
                .id();
            world
                .run_system_once(
                    move |simulation: Res<SimulationResource>,
                          policy: Res<crate::combat::CombatVisibilityPolicy>,
                          mut selection: ResMut<crate::selection::MapSelection>,
                          mut inspector: ResMut<crate::operational_ui::InspectorState>,
                          mut context: crate::selection::SelectionContext| {
                        assert!(context.select_explicit_formation(
                            formation,
                            &simulation,
                            *policy,
                            &mut selection,
                            &mut inspector,
                            false
                        ));
                    },
                )
                .expect("canonical whole-formation selection adapter");
            Some(formation)
        } else {
            None
        };
        if context == "battle" {
            let battle = state
                .combats()
                .find(|combat| combat.status() == ech_sim::CombatStatus::Active)
                .expect("tick55 active fixture combat")
                .id();
            world
                .resource_mut::<crate::combat::CombatPanelState>()
                .select(battle);
        }
        let mut probe = world.resource_mut::<Probe>();
        probe.baseline = Some(state);
        probe.selected = formation.is_none().then_some(id);
        probe.formation = formation;
        probe.anchor = Vec3::new(centre.x, height, centre.y);
        fs::create_dir_all(&probe.directory).expect("HUD probe directory");
    }
    let scene = (frame - 1) / SCENE_FRAMES;
    let offset = (frame - 1) % SCENE_FRAMES;
    if scene >= 12 {
        validate(world);
        let probe = world.resource::<Probe>();
        fs::write(probe.directory.join("frame-ui.csv"), &probe.csv).expect("HUD timings");
        eprintln!(
            "Project Echelon HUD capture PASS: 12 identical paused scenes; 1920x1080 and1280x720 window logical sizes; configured scales1.0/1.25; all three force representations; unchanged authority and empty commands. Framework injection, no manual OS input."
        );
        world.write_message(AppExit::Success);
        return;
    }
    if offset == 0 {
        configure(world, scene);
    }
    if offset == 55 {
        validate(world);
        screenshot(world, &format!("{scene:02}-hud"));
        inventory(world, scene);
    }
    if (65..=135).contains(&offset) {
        record(world, scene);
    }
}

fn validate(world: &World) {
    assert_eq!(
        world.resource::<SimulationResource>().state(),
        world
            .resource::<Probe>()
            .baseline
            .as_ref()
            .expect("baseline")
    );
    assert_eq!(
        world
            .resource::<crate::selection::MapSelection>()
            .single_selected_unit(),
        world.resource::<Probe>().selected
    );
    assert_eq!(
        world
            .resource::<crate::operational_ui::FormationSelection>()
            .selected(),
        world.resource::<Probe>().formation
    );
    assert!(
        world
            .resource::<crate::simulation::CommandQueue>()
            .is_empty()
    );
    assert!(world.resource::<crate::clock::ClockControl>().is_paused());
}

fn screenshot(world: &mut World, label: &str) {
    let path = world
        .resource::<Probe>()
        .directory
        .join(format!("{label}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("HUD screenshot")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            fs::write(&path, bytes).expect("write HUD screenshot");
        });
}

fn panel_rects(world: &mut World) -> Vec<(String, Rect)> {
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("window")
        .scale_factor()
        * world.resource::<UiScale>().0;
    world
        .query_filtered::<(
            Option<&Name>,
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            &Visibility,
            &InheritedVisibility,
            Option<&bevy::ui::CalculatedClip>,
        ), (
            With<crate::ui_theme::UiPointerSurface>,
            Without<crate::units::CounterIdentityLabel>,
            Without<crate::formation_overview_ui::FormationCounter>,
            Without<crate::macro_overview_ui::MacroCounter>,
        )>()
        .iter(world)
        .filter(|(_, node, computed, _, visible, inherited, _)| {
            node.display != Display::None
                && **visible != Visibility::Hidden
                && inherited.get()
                && computed.size().min_element() > 0.0
        })
        .filter_map(|(name, _, computed, transform, _, _, clip)| {
            let half = computed.size() * 0.5;
            let rect = Rect::from_corners(
                transform.affine().transform_point2(-half) / scale,
                transform.affine().transform_point2(half) / scale,
            );
            let rect = if let Some(clip) = clip {
                let min = rect.min.max(clip.clip.min / scale);
                let max = rect.max.min(clip.clip.max / scale);
                if max.x <= min.x || max.y <= min.y {
                    return None;
                }
                Rect::from_corners(min, max)
            } else {
                rect
            };
            Some((name.map_or("unnamed", Name::as_str).to_owned(), rect))
        })
        .collect()
}

fn union_area(rects: &[Rect], viewport: Vec2) -> f32 {
    let clipped = rects
        .iter()
        .filter_map(|rect| {
            let min = rect.min.max(Vec2::ZERO);
            let max = rect.max.min(viewport);
            (max.x > min.x && max.y > min.y).then_some(Rect::from_corners(min, max))
        })
        .collect::<Vec<_>>();
    let mut xs = clipped
        .iter()
        .flat_map(|rect| [rect.min.x, rect.max.x])
        .collect::<Vec<_>>();
    xs.sort_by(f32::total_cmp);
    xs.dedup();
    xs.windows(2)
        .map(|xs| {
            let x = (xs[0] + xs[1]) * 0.5;
            let mut ys = clipped
                .iter()
                .filter(|rect| rect.min.x <= x && x <= rect.max.x)
                .map(|rect| (rect.min.y, rect.max.y))
                .collect::<Vec<_>>();
            ys.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut total = 0.0;
            let mut end = 0.0;
            for (min, max) in ys {
                total += (max - min.max(end)).max(0.0);
                end = end.max(max);
            }
            (xs[1] - xs[0]) * total
        })
        .sum()
}

fn inventory(world: &mut World, scene: u32) {
    let panels = panel_rects(world);
    let mut text = String::from("name,min_x,min_y,max_x,max_y\n");
    for (name, rect) in panels {
        text.push_str(&format!(
            "\"{name}\",{},{},{},{}\n",
            rect.min.x, rect.min.y, rect.max.x, rect.max.y
        ));
    }
    let path = world
        .resource::<Probe>()
        .directory
        .join(format!("{scene:02}-panels.csv"));
    fs::write(path, text).expect("panel bounds");
    let mut buttons = String::from("text,min_x,min_y,max_x,max_y\n");
    let scale = world
        .query::<&Window>()
        .single(world)
        .expect("window")
        .scale_factor()
        * world.resource::<UiScale>().0;
    let labels = world
        .query::<(&Text, &ChildOf)>()
        .iter(world)
        .filter_map(|(text, parent)| {
            world
                .get::<Button>(parent.parent())
                .map(|_| (text.as_str().to_owned(), parent.parent()))
        })
        .collect::<Vec<_>>();
    for (label, entity) in labels {
        let Some(computed) = world.get::<ComputedNode>(entity) else {
            continue;
        };
        let Some(transform) = world.get::<UiGlobalTransform>(entity) else {
            continue;
        };
        if computed.size().min_element() <= 0.0
            || world
                .get::<InheritedVisibility>(entity)
                .is_none_or(|visible| !visible.get())
        {
            continue;
        }
        let half = computed.size() * 0.5;
        let rect = Rect::from_corners(
            transform.affine().transform_point2(-half) / scale,
            transform.affine().transform_point2(half) / scale,
        );
        buttons.push_str(&format!(
            "\"{}\",{},{},{},{}\n",
            label.replace('"', "\"\""),
            rect.min.x,
            rect.min.y,
            rect.max.x,
            rect.max.y
        ));
    }
    fs::write(
        world
            .resource::<Probe>()
            .directory
            .join(format!("{scene:02}-buttons.csv")),
        buttons,
    )
    .expect("button bounds");
}

fn record(world: &mut World, scene: u32) {
    // Record timing before measurement queries; instrumentation is identical
    // in the baseline and final build and excluded from the schedule sample.
    let probe = world.resource::<Probe>();
    let frame = probe.frame;
    let interval = probe.interval_ns;
    let schedule = probe.started.elapsed().as_nanos();
    let ui = probe.ui_ns;
    let window = world.query::<&Window>().single(world).expect("window");
    let (width, height, physical_width, physical_height, window_scale) = (
        window.width(),
        window.height(),
        window.physical_width(),
        window.physical_height(),
        window.scale_factor(),
    );
    let ui_scale = world.resource::<UiScale>().0;
    let configured = world
        .resource::<crate::ui_theme::OperationalUiTheme>()
        .configured_scale;
    let viewport = Vec2::new(width, height) / ui_scale;
    let panels = panel_rects(world);
    let obstruction = union_area(
        &panels.iter().map(|(_, rect)| *rect).collect::<Vec<_>>(),
        viewport,
    ) / (viewport.x * viewport.y);
    let all_nodes = world.query::<&Node>().iter(world).count();
    let visible_nodes = world
        .query::<(&Node, &ComputedNode, &InheritedVisibility, &Visibility)>()
        .iter(world)
        .filter(|(node, computed, inherited, visible)| {
            node.display != Display::None
                && computed.size().min_element() > 0.0
                && inherited.get()
                && **visible != Visibility::Hidden
        })
        .count();
    let visible_buttons = world
        .query_filtered::<(&Node, &ComputedNode, &InheritedVisibility, &Visibility), With<Button>>()
        .iter(world)
        .filter(|(node, computed, inherited, visible)| {
            node.display != Display::None
                && computed.size().min_element() > 0.0
                && inherited.get()
                && **visible != Visibility::Hidden
        })
        .count();
    let mode = world.resource::<crate::overview::Overview>().level;
    let tick = world
        .resource::<SimulationResource>()
        .clock()
        .elapsed()
        .value();
    let macro_generation = world
        .resource::<crate::macro_units::MacroUnitCache>()
        .generation;
    let micro = world.resource::<crate::units::micro_stacks::MicroStackCache>();
    let (micro_generation, visits) = (micro.content_generation, micro.last_source_visits);
    world.resource_mut::<Probe>().csv.push_str(&format!("{frame},{scene},{width},{height},{physical_width},{physical_height},{window_scale},{configured},{ui_scale},{mode:?},{interval},{schedule},{ui},{all_nodes},{visible_nodes},{visible_buttons},{},{obstruction},{tick},{macro_generation},{micro_generation},{visits}\n", panels.len()));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn obstruction_union_clips_and_does_not_double_count() {
        let rects = [
            Rect::from_corners(Vec2::new(-5., 0.), Vec2::new(10., 10.)),
            Rect::from_corners(Vec2::new(5., 5.), Vec2::new(15., 15.)),
        ];
        assert_eq!(union_area(&rects, Vec2::splat(10.)), 100.);
        assert_eq!(union_area(&rects, Vec2::splat(20.)), 175.);
    }
}
