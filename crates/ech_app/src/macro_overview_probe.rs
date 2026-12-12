//! Opt-in native presentation verification; no scenario or map data is changed.
use crate::ui_button::UiInteraction as Interaction;
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};

use crate::{
    overview::{Overview, ViewOverride},
    session::SessionAppExt,
    simulation::SimulationResource,
};

#[derive(Default, Resource)]
struct Capture {
    frame: u32,
    baseline: Option<ech_sim::GameState>,
    generation: u64,
}

pub(crate) struct MacroOverviewProbePlugin;

impl Plugin for MacroOverviewProbePlugin {
    fn build(&self, app: &mut App) {
        if std::env::var_os("ECH_OVERVIEW_CAPTURE").is_none() {
            return;
        }
        app.insert_resource(bevy::winit::WinitSettings::continuous())
            .init_resource::<Capture>()
            .add_session_systems(Last, capture);
        if candidate_capture() {
            assert!(
                std::env::var_os("ECH_SCENARIO_PROBE").is_none(),
                "candidate capture cannot run with the scenario switching probe"
            );
            app.add_systems(
                PreUpdate,
                isolate_candidate_capture
                    .after(bevy::input::InputSystems)
                    .after(bevy::ui::UiSystems::Focus)
                    .before(crate::ui_theme::route_ui_input),
            );
        }
    }
}

fn candidate_capture() -> bool {
    std::env::args().any(|a| {
        matches!(
            a.as_str(),
            "--scenario=italy-candidate" | "--scenario=italy-v3"
        )
    })
}

fn v3_capture() -> bool {
    std::env::args().any(|a| a == "--scenario=italy-v3")
}

/// A bounded automated capture must not inherit keyboard/mouse input from the
/// desktop. This system exists only for the explicit candidate capture probe.
fn isolate_candidate_capture(world: &mut World) {
    world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
    world.resource_mut::<ButtonInput<MouseButton>>().reset_all();
    for mut interaction in world.query::<&mut Interaction>().iter_mut(world) {
        if *interaction == Interaction::Pressed {
            *interaction = Interaction::None;
        }
    }
    for mut window in world.query::<&mut Window>().iter_mut(world) {
        window.set_cursor_position(None);
    }
}

fn zoom(world: &mut World, scale: f32) {
    for mut projection in world
        .query_filtered::<&mut Projection, With<Camera3d>>()
        .iter_mut(world)
    {
        if let Projection::Orthographic(ref mut projection) = *projection {
            projection.scale = scale;
        }
    }
}

fn assert_v3_context_fits(world: &mut World) {
    use crate::hud::{HudLayout, HudPanel};
    if world
        .get_resource::<HudLayout>()
        .is_none_or(|hud| hud.visible(HudPanel::TerrainDiagnostics))
    {
        crate::selection::assert_selection_readout_fits(world);
        return;
    }
    let hud = world.resource::<HudLayout>();
    assert!(hud.rect(HudPanel::TerrainDiagnostics).is_none());
    assert!(hud.visible(HudPanel::Inspector));
    let raw_hidden = world
        .query::<(&HudPanel, &Node, &ComputedNode)>()
        .iter(world)
        .find_map(|(panel, node, computed)| {
            (*panel == HudPanel::TerrainDiagnostics)
                .then_some(node.display == Display::None && computed.size() == Vec2::ZERO)
        });
    assert_eq!(
        raw_hidden,
        Some(true),
        "hidden diagnostics have no layout or hit surface"
    );
    let readout_hidden = world
        .query::<(&Name, &ComputedNode)>()
        .iter(world)
        .find_map(|(name, computed)| {
            (name.as_str() == "Micro hex selection readout")
                .then_some(computed.size() == Vec2::ZERO)
        });
    assert_eq!(
        readout_hidden,
        Some(true),
        "hidden raw text has no rendered bounds"
    );
    let viewport = {
        let window = world
            .query::<&Window>()
            .single(world)
            .expect("one V3 window");
        Vec2::new(
            window.physical_width() as f32,
            window.physical_height() as f32,
        )
    };
    let inspector = world
        .query::<(
            &HudPanel,
            &Node,
            &ComputedNode,
            &UiGlobalTransform,
            &InheritedVisibility,
        )>()
        .iter(world)
        .find_map(|(panel, node, computed, transform, visibility)| {
            (*panel == HudPanel::Inspector).then(|| {
                let half = computed.size() * 0.5;
                let rect = Rect::from_corners(
                    transform.affine().transform_point2(-half),
                    transform.affine().transform_point2(half),
                );
                node.display != Display::None
                    && node.overflow == Overflow::scroll_y()
                    && visibility.get()
                    && computed.size().min_element() > 0.0
                    && rect.min.cmpge(Vec2::ZERO).all()
                    && rect.max.cmple(viewport).all()
            })
        });
    assert_eq!(
        inspector,
        Some(true),
        "contextual Inspector is visible, bounded and scrollable"
    );
    let focus = world.resource::<crate::operational_ui::InspectorState>();
    assert_eq!(focus.focus(), crate::operational_ui::InspectorFocus::Local);
    assert!(
        focus.local_inspection().is_some(),
        "local breakdown context retained"
    );
    eprintln!(
        "Project Echelon V3 contextual fit: local Inspector visible and bounded; hidden raw diagnostics have no rendered bounds or HUD hit rectangle"
    );
}

fn screenshot(world: &mut World, name: &str) {
    if candidate_capture() {
        let data = world
            .resource::<crate::session::ImportedTerrain>()
            .0
            .as_ref()
            .expect("candidate terrain remains loaded");
        assert_eq!(
            data.metadata["candidate"]["schema_version"], 1,
            "capture changed to another scenario"
        );
        assert!(data.candidate_data.is_some());
        if v3_capture() {
            assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
            assert!(
                data.candidate_data
                    .as_ref()
                    .and_then(|d| d.places.as_ref())
                    .is_some()
            );
        }
        eprintln!(
            "Project Echelon candidate capture: {name}; {} cells, {} parents, {} canonical river sides",
            data.cells.len(),
            data.macros.len(),
            data.rivers.edges.len()
        );
        if v3_capture() {
            assert_v3_context_fits(world);
            let visible = world
                .query_filtered::<&Visibility, With<crate::geographic_labels::GeographicLabel>>()
                .iter(world)
                .filter(|&&v| v == Visibility::Visible)
                .count();
            eprintln!("Project Echelon V3 geographic labels: {visible} visible");
            if matches!(name, "01-close-auto" | "06-named-lake") {
                assert!(visible > 0, "named V3 capture must show geographic labels");
            }
        }
        assert_eq!(
            world
                .query_filtered::<Entity, With<crate::rivers::RiverOverlay>>()
                .iter(world)
                .count(),
            1,
            "candidate river mesh must be present"
        );
    }
    let directory = std::env::var_os("ECH_OVERVIEW_CAPTURE_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(if v3_capture() {
                "map-generation/output/northern-italy-v3/captures"
            } else if candidate_capture() {
                "map-generation/output/northern-italy-candidate/captures"
            } else {
                "artifacts/zoom-macro-overview-v1"
            })
        });
    if let Err(error) = std::fs::create_dir_all(&directory) {
        panic!("native overview capture directory: {error}");
    }
    let path = directory.join(format!("{name}.ppm"));
    world
        .spawn(Screenshot::primary_window())
        .observe(move |event: On<ScreenshotCaptured>| {
            let image = event
                .image
                .clone()
                .try_into_dynamic()
                .expect("native screenshot image")
                .to_rgb8();
            let mut bytes = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
            bytes.extend_from_slice(image.as_raw());
            std::fs::write(&path, bytes).expect("write native overview screenshot");
        });
    eprintln!("Project Echelon overview capture: {name}");
}

fn close_zoom(world: &World) -> f32 {
    if candidate_capture() {
        // Frame the named cell at the existing permitted close limit, then assert
        // the actual Auto result using the current camera projection.
        world
            .resource::<crate::camera::OperationalCameraSettings>()
            .minimum_zoom_scale
    } else {
        0.9
    }
}

fn projected_hex_pixels(world: &mut World) -> Option<f32> {
    let ui_scale = world
        .get_resource::<bevy::ui::UiScale>()
        .map_or(1.0, |s| s.0);
    let mut cameras = world.query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>();
    let (camera, transform) = cameras.single(world).ok()?;
    let anchor = transform.translation() + transform.forward() * 10.0;
    let origin = camera.world_to_viewport(transform, anchor).ok()?;
    [Vec3::X, Vec3::Z]
        .into_iter()
        .filter_map(|axis| {
            camera
                .world_to_viewport(transform, anchor + axis * crate::map_layout::HEX_SIDE * 2.0)
                .ok()
                .map(|edge| edge.distance(origin) / ui_scale)
        })
        .max_by(f32::total_cmp)
}

fn focus_candidate_po(world: &mut World) {
    let terrain = world
        .resource::<crate::session::ImportedTerrain>()
        .0
        .as_ref()
        .expect("candidate terrain");
    let corners = terrain.rivers.metadata["mandatory_paths"][0]["corner_ids"]
        .as_array()
        .expect("mandatory Po corners");
    let middle = (corners.len() - 1) / 2;
    let edge = terrain
        .rivers
        .edges
        .iter()
        .find(|edge| {
            let ids = edge.source["corner_ids"]
                .as_array()
                .expect("validated edge corners");
            ids.contains(&corners[middle]) && ids.contains(&corners[middle + 1])
        })
        .expect("middle mandatory Po edge is published");
    let coordinate = edge
        .cells
        .into_iter()
        .find(|coord| terrain.cells.contains_key(coord))
        .expect("active Po incidence");
    let center = (crate::map_layout::micro_hex_center_xz(edge.cells[0])
        + crate::map_layout::micro_hex_center_xz(edge.cells[1]))
        * 0.5;
    let height = edge
        .cells
        .into_iter()
        .filter_map(|coord| terrain.map.get(coord))
        .map(|tile| crate::terrain::elevation_to_world_height(tile.elevation()))
        .fold(0.0, f32::max);
    eprintln!(
        "Project Echelon candidate Po close capture: edge {} cells {}",
        edge.source["edge_id"], edge.source["cells"]
    );
    world
        .resource_mut::<crate::selection::MapSelection>()
        .set_selected(Some(coordinate));
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(Vec3::new(center.x, height, center.y));
}

fn focus_v3_lake(world: &mut World) {
    let terrain = world
        .resource::<crate::session::ImportedTerrain>()
        .0
        .as_ref()
        .expect("V3 terrain");
    let places = terrain
        .candidate_data
        .as_ref()
        .and_then(|d| d.places.as_ref())
        .expect("V3 places");
    let lake = places
        .lakes
        .iter()
        .max_by_key(|p| p.member_global_ids.len())
        .expect("V3 named lake");
    let coord = *terrain
        .cells
        .iter()
        .find(|(_, c)| c.global_id == lake.anchor_global_id)
        .expect("lake anchor")
        .0;
    let center = crate::map_layout::micro_hex_center_xz(coord);
    let height = crate::terrain::elevation_to_world_height(
        terrain.map.get(coord).expect("lake terrain").elevation(),
    );
    eprintln!(
        "Project Echelon V3 lake capture: {} in {}",
        lake.name, lake.anchor_global_id
    );
    world
        .resource_mut::<crate::selection::MapSelection>()
        .set_selected(Some(coord));
    world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
        Some(Vec3::new(center.x, height, center.y));
}

fn capture(world: &mut World) {
    world.resource_mut::<Capture>().frame += 1;
    let frame = world.resource::<Capture>().frame;
    match frame {
        1 => {
            assert!(world.resource::<crate::clock::ClockControl>().is_paused());
            let baseline = world.resource::<SimulationResource>().state().clone();
            world.resource_mut::<Capture>().baseline = Some(baseline);
            for mut window in world.query::<&mut Window>().iter_mut(world) {
                window.resolution.set(1920.0, 1080.0);
            }
            if candidate_capture() {
                let terrain = world
                    .resource::<crate::session::ImportedTerrain>()
                    .0
                    .as_ref()
                    .expect("candidate terrain");
                let data = terrain
                    .candidate_data
                    .as_ref()
                    .expect("candidate observations");
                let place = data
                    .settlements
                    .values()
                    .find(|place| matches!(place.name.as_str(), "Milano" | "Milan"))
                    .expect("candidate includes Milan");
                let coordinate = *terrain
                    .cells
                    .iter()
                    .find(|(_, cell)| cell.global_id == place.global_id)
                    .expect("named cell is loaded")
                    .0;
                let center = crate::map_layout::micro_hex_center_xz(coordinate);
                let height = crate::terrain::elevation_to_world_height(
                    terrain
                        .map
                        .get(coordinate)
                        .expect("named terrain")
                        .elevation(),
                );
                eprintln!(
                    "Project Echelon candidate inspector capture: {} in global hex {}",
                    place.name, place.global_id
                );
                world
                    .resource_mut::<crate::selection::MapSelection>()
                    .set_selected(Some(coordinate));
                world.resource_mut::<crate::camera::CameraFocusRequest>().0 =
                    Some(Vec3::new(center.x, height, center.y));
            }
            zoom(world, close_zoom(world));
        }
        3 if v3_capture() && world.contains_resource::<crate::hud::HudLayout>() => {
            assert!(crate::hud_probe::click_hud_button(world, "Menu"));
        }
        5 if v3_capture() && world.contains_resource::<crate::hud::HudLayout>() => {
            assert!(
                crate::hud_probe::click_hud_button(world, "Developer  ·  F3"),
                "rendered developer drawer tab"
            );
        }
        10 if v3_capture() && world.contains_resource::<crate::hud::HudLayout>() => {
            assert!(
                crate::hud_probe::click_hud_button(world, "Terrain / GIS"),
                "rendered terrain diagnostics tab"
            );
        }
        35 => {
            let pixels = projected_hex_pixels(world);
            eprintln!("Project Echelon overview close capture: projected hex pixels {pixels:?}");
            assert!(
                !world.resource::<Overview>().enabled,
                "close view projected hex pixels {pixels:?}"
            );
            screenshot(world, "01-close-auto");
        }
        50 => zoom(world, 4.0),
        85 => {
            let pixels = projected_hex_pixels(world);
            eprintln!("Project Echelon overview macro capture: projected hex pixels {pixels:?}");
            assert!(world.resource::<Overview>().enabled);
            assert_eq!(
                world.resource::<Overview>().view_override,
                ViewOverride::Auto
            );
            world.resource_mut::<Capture>().generation = world
                .resource::<crate::macro_units::MacroUnitCache>()
                .generation;
            screenshot(world, "02-dense-overview-auto");
        }
        95 => {
            let key = world
                .resource::<crate::macro_units::MacroUnitCache>()
                .summaries
                .keys()
                .next()
                .copied();
            if let Some(key) = key {
                world
                    .resource_mut::<crate::macro_overview_ui::MacroOverviewState>()
                    .show_macro(key);
            }
        }
        125 => screenshot(world, "03-local-breakdown"),
        140 => world.resource_mut::<Overview>().terrain_only = true,
        170 => screenshot(world, "04-terrain-only"),
        185 => {
            world.resource_mut::<Overview>().terrain_only = false;
            zoom(world, close_zoom(world));
            if candidate_capture() {
                focus_candidate_po(world);
            }
        }
        215 => {
            assert!(!world.resource::<Overview>().enabled);
            screenshot(world, "05-close-restored");
        }
        225 if v3_capture() => focus_v3_lake(world),
        255 if v3_capture() => screenshot(world, "06-named-lake"),
        frame if frame == if v3_capture() { 285 } else { 235 } => {
            assert_eq!(
                world.resource::<SimulationResource>().state(),
                world
                    .resource::<Capture>()
                    .baseline
                    .as_ref()
                    .expect("capture baseline")
            );
            assert!(
                world
                    .resource::<crate::simulation::CommandQueue>()
                    .is_empty()
            );
            assert_eq!(
                world
                    .resource::<crate::macro_units::MacroUnitCache>()
                    .generation,
                world.resource::<Capture>().generation
            );
            eprintln!(
                "Project Echelon overview capture: PASS automatic close/overview/close, idle cache, terrain-only, unchanged authoritative state and empty command queue"
            );
            world.write_message(AppExit::Success);
        }
        _ => {}
    }
}
