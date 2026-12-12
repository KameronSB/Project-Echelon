//! Cached geographic labels. Projection and decluttering are client-local only.
use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::micro_hex_center_xz,
    session::{ImportedTerrain, SessionAppExt},
    terrain::elevation_to_world_height,
    ui_theme::{UiPointerSurface, UiScaleContext},
};
use bevy::{ecs::system::SystemParam, prelude::*, window::PrimaryWindow};

const MAX_LABELS: usize = 24;
const MAX_CACHED_LABELS: usize = 128;

#[derive(Component)]
pub(crate) struct GeographicLabel(String);

struct PlaceLabel {
    id: String,
    name: String,
    lake: bool,
    global_id: u32,
    coordinate: ech_core::MicroHexCoord,
    anchor_policy: &'static str,
    source_world: Option<Vec3>,
    anchor: Vec3,
    size: Vec2,
}

/// Screen-space layout policy. Geographic transform signs never belong here.
#[derive(Resource)]
struct LabelLayoutSettings {
    maximum_labels: usize,
    maximum_center_displacement: f32,
    diagnostic: bool,
}

impl Default for LabelLayoutSettings {
    fn default() -> Self {
        Self {
            maximum_labels: MAX_LABELS,
            maximum_center_displacement: 72.0,
            diagnostic: false,
        }
    }
}

pub(crate) fn set_diagnostic_mode(world: &mut World, enabled: bool) {
    world.resource_mut::<LabelLayoutSettings>().diagnostic = enabled;
}

pub(crate) fn diagnostic_control_anchors(
    world: &World,
) -> Vec<(String, ech_core::MicroHexCoord, Vec3)> {
    world
        .resource::<GeographicLabelCache>()
        .labels
        .iter()
        .map(|place| (place.name.clone(), place.coordinate, place.anchor))
        .collect()
}

#[derive(Resource, Default)]
struct GeographicLabelCache {
    labels: Vec<PlaceLabel>,
    cell_geometry: std::collections::BTreeMap<u32, (ech_core::MicroHexCoord, f32)>,
}

#[derive(Resource, Default)]
struct PlaceHighlight {
    selected: Option<Option<ech_core::MicroHexCoord>>,
    layer: ManagedMeshLayer,
    material: Option<Handle<StandardMaterial>>,
}

#[derive(Component)]
struct PlaceHighlightMesh;

pub(crate) struct GeographicLabelsPlugin;
impl Plugin for GeographicLabelsPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<GeographicLabelCache>()
            .init_session_resource::<LabelLayoutSettings>()
            .init_session_resource::<PlaceHighlight>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PostUpdate,
                highlight_selection
                    .after(crate::selection::SelectionResolved)
                    .before(bevy::asset::AssetEventSystems)
                    .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
                    .before(bevy::camera::visibility::VisibilitySystems::CalculateBounds),
            )
            .add_session_systems(
                PostUpdate,
                project
                    .after(crate::selection::PointerUiGeometryResolved)
                    .after(bevy::camera::CameraUpdateSystems)
                    .before(bevy::ui::UiSystems::Layout),
            );
    }
}

fn setup(
    mut commands: Commands,
    imported: Res<ImportedTerrain>,
    mut cache: ResMut<GeographicLabelCache>,
    font: Res<crate::oob_panel::BrowserFont>,
) {
    cache.labels.clear();
    cache.cell_geometry.clear();
    let Some(data) = imported.0.as_ref() else {
        return;
    };
    let Some(places) = data.candidate_data.as_ref().and_then(|d| d.places.as_ref()) else {
        return;
    };
    let mut records = places
        .cities
        .iter()
        .map(|p| (false, p))
        .chain(places.lakes.iter().map(|p| (true, p)))
        .collect::<Vec<_>>();
    // Largest named footprints are retained first; IDs make equal-size ties stable.
    records.sort_by(|(lake_a, a), (lake_b, b)| {
        lake_a
            .cmp(lake_b)
            .then_with(|| {
                b.source_population_for_label_rank
                    .cmp(&a.source_population_for_label_rank)
            })
            .then_with(|| b.member_global_ids.len().cmp(&a.member_global_ids.len()))
            .then_with(|| a.id.cmp(&b.id))
    });
    let coordinates = data
        .cells
        .iter()
        .map(|(&coord, cell)| (cell.global_id, coord))
        .collect::<std::collections::BTreeMap<_, _>>();
    cache.cell_geometry = coordinates
        .iter()
        .filter_map(|(&id, &coord)| {
            data.map
                .get(coord)
                .map(|tile| (id, (coord, elevation_to_world_height(tile.elevation()))))
        })
        .collect();
    for (lake, place) in records.into_iter().take(MAX_CACHED_LABELS) {
        let Some(&coord) = coordinates.get(&place.anchor_global_id) else {
            continue;
        };
        let Some(tile) = data.map.get(coord) else {
            continue;
        };
        let center = place
            .anchor_lonlat
            .and_then(|point| geographic_point_xz(data, coord, point))
            .unwrap_or_else(|| micro_hex_center_xz(coord));
        let height = elevation_to_world_height(tile.elevation()) + 0.12;
        let source_point = place.anchor_lonlat.or_else(|| {
            let source = &data
                .candidate_data
                .as_ref()?
                .settlements
                .get(&place.geoname_id?)?
                .source;
            Some([source["longitude"].as_f64()?, source["latitude"].as_f64()?])
        });
        let source_world = source_point
            .and_then(|point| geographic_point_xz(data, coord, point))
            .map(|p| Vec3::new(p.x, height, p.y));
        let text = bounded_name(&place.name);
        let font_size = if lake { 13.0 } else { 14.0 };
        let size = Vec2::new(text.chars().count() as f32 * font_size * 0.65 + 12.0, 24.0);
        cache.labels.push(PlaceLabel {
            id: place.id.clone(),
            name: text.clone(),
            lake,
            global_id: place.anchor_global_id,
            coordinate: coord,
            anchor_policy: if place.anchor_lonlat.is_some() {
                "lake_interior_point"
            } else {
                "cell_centre"
            },
            source_world,
            anchor: Vec3::new(center.x, height, center.y),
            size,
        });
        commands.spawn((
            GeographicLabel(place.id.clone()),
            Text::new(text),
            TextFont {
                font: font.0.clone().into(),
                font_size: FontSize::Px(font_size),
                weight: bevy::text::FontWeight::MEDIUM,
                ..default()
            },
            TextLayout::no_wrap(),
            TextColor(if lake {
                Color::srgb(0.69, 0.88, 1.0)
            } else {
                Color::srgb(1.0, 0.96, 0.83)
            }),
            BackgroundColor(Color::srgba(0.06, 0.095, 0.122, 0.78)),
            Node {
                position_type: PositionType::Absolute,
                width: px(size.x),
                height: px(size.y),
                padding: UiRect::horizontal(px(6)),
                border_radius: BorderRadius::all(px(3)),
                ..default()
            },
            Visibility::Hidden,
            GlobalZIndex(6),
            bevy::ui::FocusPolicy::Pass,
        ));
    }
}

/// Load-time conversion of a retained source point; geographic east/north use
/// the same fractional axial presentation transform as every other map layer.
fn geographic_point_xz(
    data: &ech_core::imported_map::ImportedMap,
    coordinate: ech_core::MicroHexCoord,
    [longitude, latitude]: [f64; 2],
) -> Option<Vec2> {
    let cell = data.cells.get(&coordinate)?.hybrid.as_ref()?;
    let grid = &data.metadata["grid"];
    let radius = grid["earth_radius_m"].as_f64()?
        * grid["true_scale_latitude_deg"].as_f64()?.to_radians().cos();
    let side = grid["projected_micro_side_m"].as_f64()?;
    let east = radius * longitude.to_radians() - cell.center_x_m;
    let north = radius
        * (std::f64::consts::FRAC_PI_4 + latitude.to_radians() * 0.5)
            .tan()
            .ln()
        - cell.center_y_m;
    let q = north / (1.5 * side);
    let r = -east / (3.0_f64.sqrt() * side) - q * 0.5;
    let point = micro_hex_center_xz(coordinate)
        + crate::map_layout::fractional_axial_to_world_xz(Vec2::new(q as f32, r as f32));
    point.is_finite().then_some(point)
}

fn bounded_name(name: &str) -> String {
    if name.chars().count() <= 30 {
        name.to_owned()
    } else {
        format!("{}…", name.chars().take(29).collect::<String>())
    }
}

/// Insets each associated cell's rim so existing terrain and river sides stay visible.
fn association_geometry(
    cells: impl IntoIterator<Item = (ech_core::MicroHexCoord, f32)>,
) -> GeneratedGeometry {
    let mut geometry = MeshData::default();
    for (coord, height) in cells {
        let center = micro_hex_center_xz(coord);
        for edge in 0..6 {
            let angle_a = edge as f32 * std::f32::consts::PI / 3.0;
            let angle_b = (edge + 1) as f32 * std::f32::consts::PI / 3.0;
            let a = Vec2::new(angle_a.cos(), angle_a.sin());
            let b = Vec2::new(angle_b.cos(), angle_b.sin());
            let base = geometry.positions.len() as u32;
            for point in [a * 0.91, a * 0.96, b * 0.96, b * 0.91] {
                let point = center + point * crate::map_layout::HEX_SIDE;
                geometry.positions.push([point.x, height + 0.09, point.y]);
                geometry.normals.push([0.0, 1.0, 0.0]);
            }
            geometry
                .indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    GeneratedGeometry::from_mesh_data(geometry)
}

#[allow(clippy::too_many_arguments)]
fn highlight_selection(
    mut commands: Commands,
    imported: Res<ImportedTerrain>,
    selection: Res<crate::selection::MapSelection>,
    cache: Res<GeographicLabelCache>,
    mut highlight: ResMut<PlaceHighlight>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut overlays: Query<&mut Visibility, With<PlaceHighlightMesh>>,
) {
    let selected = selection.selected();
    if highlight.selected == Some(selected) {
        return;
    }
    highlight.selected = Some(selected);
    let mut members = std::collections::BTreeSet::new();
    if let Some(data) = imported.0.as_ref()
        && let Some(places) = data.candidate_data.as_ref().and_then(|d| d.places.as_ref())
        && let Some(cell) = selected.and_then(|coord| data.cells.get(&coord))
    {
        for place in [
            places.city_for_cell(cell.global_id),
            places.lake_for_cell(cell.global_id),
        ]
        .into_iter()
        .flatten()
        {
            members.extend(place.member_global_ids.iter().copied());
        }
    }
    let geometry = association_geometry(
        members
            .into_iter()
            .filter_map(|id| cache.cell_geometry.get(&id).copied()),
    );
    match highlight.layer.apply(geometry, &mut meshes) {
        ManagedMeshChange::None => {}
        ManagedMeshChange::Hide(entity) => {
            if let Ok(mut visibility) = overlays.get_mut(entity) {
                *visibility = Visibility::Hidden;
            }
        }
        ManagedMeshChange::Show(entity) => {
            if let Ok(mut visibility) = overlays.get_mut(entity) {
                *visibility = Visibility::Visible;
            }
        }
        ManagedMeshChange::Spawn(mesh) => {
            let material = highlight
                .material
                .get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        base_color: Color::srgb(1.0, 0.93, 0.52),
                        unlit: true,
                        cull_mode: None,
                        ..default()
                    })
                })
                .clone();
            let entity = commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    Transform::IDENTITY,
                    Visibility::Visible,
                    PlaceHighlightMesh,
                ))
                .id();
            highlight.layer.set_entity(entity);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Region {
    min: Vec2,
    max: Vec2,
}
impl Region {
    fn at(min: Vec2, size: Vec2) -> Self {
        Self {
            min,
            max: min + size,
        }
    }
    fn overlaps(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }
    fn inside(self, viewport: Vec2) -> bool {
        self.min.is_finite()
            && self.max.is_finite()
            && self.min.cmpge(Vec2::splat(4.0)).all()
            && self.max.cmple(viewport - Vec2::splat(4.0)).all()
    }
}

/// Never clamp off-map anchors onto the screen edge or cover an occupied panel.
#[cfg(test)]
fn place_labels(
    candidates: &[(usize, Vec2, Vec2)],
    viewport: Vec2,
    blocked: &[Region],
) -> Vec<(usize, Region)> {
    place_labels_with_settings(
        candidates,
        viewport,
        blocked,
        &LabelLayoutSettings::default(),
    )
}

/// Read-only opt-in evidence from the actual loaded cache and rendered entities.
/// The caller runs after UI layout. No GIS, pathfinding or simulation work runs here.
pub(crate) fn diagnostic_snapshot(world: &mut World) -> String {
    let entities = world
        .query::<(
            Entity,
            &GeographicLabel,
            &Node,
            &Visibility,
            &Text,
            &ComputedNode,
            &UiGlobalTransform,
        )>()
        .iter(world)
        .map(
            |(entity, label, node, visibility, text, computed, transform)| {
                (
                    label.0.clone(),
                    (
                        entity,
                        node.clone(),
                        *visibility,
                        text.0.clone(),
                        computed.size(),
                        transform.affine().translation,
                    ),
                )
            },
        )
        .collect::<std::collections::BTreeMap<_, _>>();
    let camera = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .single(world)
        .ok()
        .map(|(camera, transform)| (camera.clone(), *transform));
    let window = world
        .query_filtered::<&Window, With<PrimaryWindow>>()
        .single(world)
        .ok()
        .cloned();
    let Some(((camera, transform), window)) = camera.zip(window) else {
        return "null".into();
    };
    let scale = world.resource::<UiScale>().0;
    let ui = UiScaleContext::from_window(&window, scale);
    let Some(data) = world.resource::<ImportedTerrain>().0.as_ref() else {
        return "null".into();
    };
    // Reuse the loader's JSON value type, without a new application dependency.
    let mut empty = data.metadata.clone();
    if let Some(object) = empty.as_object_mut() {
        object.clear();
    }
    let mut records = Vec::new();
    for place in &world.resource::<GeographicLabelCache>().labels {
        let mut record = empty.clone();
        record["id"] = place.id.clone().into();
        record["name"] = place.name.clone().into();
        record["kind"] = if place.lake { "lake" } else { "city" }.into();
        record["loaded_anchor_global_id"] = place.global_id.into();
        record["loaded_coordinate"] = vec![place.coordinate.q(), place.coordinate.r()].into();
        record["world_anchor"] = place.anchor.to_array().to_vec().into();
        record["anchor_policy"] = place.anchor_policy.into();
        record["source_world"] = place.source_world.map(|p| p.to_array().to_vec()).into();
        let screen = camera.world_to_viewport(&transform, place.anchor).ok();
        let point = screen.and_then(|p| ui.screen_to_ui(p));
        record["screen_anchor"] = screen.map(|p| p.to_array().to_vec()).into();
        record["ui_anchor"] = point.map(|p| p.to_array().to_vec()).into();
        if let Some(candidate) = &data.candidate_data
            && let Some(id) = place
                .id
                .strip_prefix("geonames:")
                .and_then(|id| id.parse::<u64>().ok())
            && let Some(source) = candidate.settlements.get(&id)
        {
            record["loaded_source_record"] = source.source.clone();
        }
        let mut reason = "missing_entity";
        if let Some((entity, node, visibility, text, size, center)) = entities.get(&place.id) {
            assert_eq!(
                text, &place.name,
                "label entity identity must match its cache"
            );
            record["entity"] = format!("{entity:?}").into();
            record["entity_text"] = text.clone().into();
            let visible = *visibility == Visibility::Visible;
            reason = if visible {
                "visible"
            } else if point.is_none() {
                "projection_rejected"
            } else if point
                .is_some_and(|p| !p.cmpge(Vec2::ZERO).all() || !p.cmple(ui.logical_size()).all())
            {
                "offscreen_anchor"
            } else {
                "layout_collision_edge_or_priority_limit"
            };
            if visible && let (Val::Px(left), Val::Px(top)) = (node.left, node.top) {
                let min = Vec2::new(left, top);
                record["label_rect_ui"] = vec![left, top, place.size.x, place.size.y].into();
                record["label_offset_ui"] = point.map(|p| (min - p).to_array().to_vec()).into();
                record["label_center_displacement_ui"] =
                    point.map(|p| (min + place.size * 0.5).distance(p)).into();
                let actual_min = (*center - *size * 0.5) / (scale * window.scale_factor());
                record["computed_rect_ui"] = vec![
                    actual_min.x,
                    actual_min.y,
                    size.x / (scale * window.scale_factor()),
                    size.y / (scale * window.scale_factor()),
                ]
                .into();
            }
        }
        record["visibility_reason"] = reason.into();
        records.push(record);
    }
    let mut result = empty;
    result["records"] = records.into();
    result["ui_scale"] = scale.into();
    result["window_scale_factor"] = window.scale_factor().into();
    result["viewport_ui"] = ui.logical_size().to_array().to_vec().into();
    result["diagnostic_layout"] = world.resource::<LabelLayoutSettings>().diagnostic.into();
    result.to_string()
}

fn place_labels_with_settings(
    candidates: &[(usize, Vec2, Vec2)],
    viewport: Vec2,
    blocked: &[Region],
    settings: &LabelLayoutSettings,
) -> Vec<(usize, Region)> {
    let mut accepted: Vec<(usize, Region)> = Vec::new();
    for &(index, point, size) in candidates {
        if !settings.diagnostic && accepted.len() == settings.maximum_labels {
            break;
        }
        if !point.is_finite() || !point.cmpge(Vec2::ZERO).all() || !point.cmple(viewport).all() {
            continue;
        }
        if settings.diagnostic {
            // Fixed offset; no collision avoidance, edge clamping or priority cap.
            accepted.push((index, Region::at(point + Vec2::splat(6.0), size)));
            continue;
        }
        let offsets = [
            Vec2::new(-size.x * 0.5, 9.0),
            Vec2::new(-size.x * 0.5, -size.y - 9.0),
            Vec2::new(12.0, -size.y * 0.5),
            Vec2::new(-size.x - 12.0, -size.y * 0.5),
        ];
        if let Some(region) = offsets
            .into_iter()
            .map(|offset| Region::at(point + offset, size))
            .find(|region| {
                let spaced = Region {
                    min: region.min - Vec2::splat(3.0),
                    max: region.max + Vec2::splat(3.0),
                };
                region.inside(viewport)
                    && ((region.min + region.max) * 0.5).distance(point)
                        <= settings.maximum_center_displacement
                    && !blocked.iter().any(|other| spaced.overlaps(*other))
                    && !accepted.iter().any(|(_, other)| spaced.overlaps(*other))
            })
        {
            accepted.push((index, region));
        }
    }
    accepted
}

#[derive(SystemParam)]
struct View<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cameras: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<Camera3d>>,
    scale: Res<'w, UiScale>,
    cache: Res<'w, GeographicLabelCache>,
    settings: Res<'w, LabelLayoutSettings>,
}
type Obstacles<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        &'static InheritedVisibility,
        &'static Visibility,
        &'static Node,
    ),
    (
        Or<(
            With<UiPointerSurface>,
            With<crate::units::CounterLabelObstacle>,
        )>,
        Without<GeographicLabel>,
    ),
>;

fn project(
    view: View,
    obstacles: Obstacles,
    mut labels: Query<(&GeographicLabel, &mut Node, &mut Visibility)>,
) {
    let Some((window, (camera, transform))) =
        view.windows.single().ok().zip(view.cameras.single().ok())
    else {
        return;
    };
    let ui = UiScaleContext::from_window(window, view.scale.0);
    let pixel_scale = view.scale.0 * window.scale_factor();
    let blocked = obstacles
        .iter()
        .filter_map(|(computed, transform, inherited, visibility, node)| {
            if *visibility == Visibility::Hidden
                || !inherited.get()
                || node.display == Display::None
            {
                return None;
            }
            let half = computed.size() * 0.5;
            let corners = [
                -half,
                half,
                Vec2::new(-half.x, half.y),
                Vec2::new(half.x, -half.y),
            ]
            .map(|point| transform.affine().transform_point2(point) / pixel_scale);
            Some(Region {
                min: corners
                    .into_iter()
                    .fold(Vec2::splat(f32::INFINITY), Vec2::min),
                max: corners
                    .into_iter()
                    .fold(Vec2::splat(f32::NEG_INFINITY), Vec2::max),
            })
        })
        .collect::<Vec<_>>();
    let candidates = view
        .cache
        .labels
        .iter()
        .enumerate()
        .filter_map(|(index, place)| {
            let point = camera
                .world_to_viewport(transform, place.anchor)
                .ok()
                .and_then(|p| ui.screen_to_ui(p))?;
            Some((index, point, place.size))
        })
        .collect::<Vec<_>>();
    let placements =
        place_labels_with_settings(&candidates, ui.logical_size(), &blocked, &view.settings);
    let placements = placements
        .into_iter()
        .filter_map(|(index, region)| {
            view.cache
                .labels
                .get(index)
                .map(|place| (place.id.as_str(), region))
        })
        .collect::<std::collections::BTreeMap<_, _>>();
    for (label, mut node, mut visibility) in &mut labels {
        if let Some(region) = placements.get(label.0.as_str()) {
            if (node.left, node.top) != (px(region.min.x), px(region.min.y)) {
                node.left = px(region.min.x);
                node.top = px(region.min.y);
            }
            visibility.set_if_neq(Visibility::Visible);
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_labels_keep_fixed_anchors_without_collision_or_edge_clamping() {
        let viewport = Vec2::new(800.0, 600.0);
        let candidates = [
            (17, Vec2::new(799.0, 599.0), Vec2::new(200.0, 24.0)),
            (42, Vec2::new(799.0, 599.0), Vec2::new(120.0, 24.0)),
            (99, Vec2::new(801.0, 599.0), Vec2::new(100.0, 24.0)),
        ];
        let original = candidates;
        let blocked = [Region::at(Vec2::ZERO, viewport)];
        let settings = LabelLayoutSettings {
            diagnostic: true,
            ..default()
        };
        let placed = place_labels_with_settings(&candidates, viewport, &blocked, &settings);
        assert_eq!(placed.len(), 2);
        for (id, region) in placed {
            assert!(id == 17 || id == 42);
            assert_eq!(region.min, Vec2::new(805.0, 605.0));
        }
        assert_eq!(candidates, original);
        assert!(place_labels(&candidates, viewport, &blocked).is_empty());
    }

    #[test]
    fn decluttering_has_a_configured_displacement_bound_and_never_moves_anchors() {
        let candidates = (0..128)
            .map(|id| {
                (
                    id,
                    Vec2::new(
                        200.0 + (id % 8) as f32 * 55.0,
                        130.0 + (id / 8) as f32 * 22.0,
                    ),
                    Vec2::new(120.0, 24.0),
                )
            })
            .collect::<Vec<_>>();
        let original = candidates.clone();
        for maximum in [8.0, 30.0, 72.0] {
            let settings = LabelLayoutSettings {
                maximum_center_displacement: maximum,
                ..default()
            };
            let placed =
                place_labels_with_settings(&candidates, Vec2::new(900.0, 650.0), &[], &settings);
            assert!(placed.len() <= settings.maximum_labels);
            for (id, region) in placed {
                assert!(((region.min + region.max) * 0.5).distance(candidates[id].1) <= maximum);
            }
        }
        assert_eq!(candidates, original);
    }
    #[test]
    fn selected_place_geometry_covers_each_member_and_keeps_one_stable_mesh() {
        let cells = [
            (ech_core::MicroHexCoord::new(-3, 2), 0.5),
            (ech_core::MicroHexCoord::new(-2, 2), 0.7),
        ];
        let geometry = association_geometry(cells);
        let GeneratedGeometry::NonEmpty(data) = &geometry else {
            panic!("members have geometry")
        };
        assert_eq!(data.positions.len(), 2 * 6 * 4);
        assert!(data.is_valid());
        assert_eq!(geometry, association_geometry(cells));
        assert_eq!(association_geometry([]), GeneratedGeometry::Empty);
        let mut assets = Assets::<Mesh>::default();
        let mut layer = ManagedMeshLayer::default();
        let ManagedMeshChange::Spawn(first) = layer.apply(geometry, &mut assets) else {
            panic!("first mesh")
        };
        layer.set_entity(Entity::PLACEHOLDER);
        assert!(matches!(
            layer.apply(association_geometry([cells[0]]), &mut assets),
            ManagedMeshChange::Show(_)
        ));
        assert_eq!(layer.mesh().unwrap().id(), first.id());
        assert!(matches!(
            layer.apply(GeneratedGeometry::Empty, &mut assets),
            ManagedMeshChange::Hide(_)
        ));
        assert_eq!(assets.len(), 1);
    }
    #[test]
    fn geographic_labels_stay_bounded_stable_and_clear_of_panels_and_each_other() {
        let candidates = (0..100)
            .map(|i| {
                (
                    i,
                    Vec2::new(
                        120.0 + (i % 10) as f32 * 60.0,
                        90.0 + (i / 10) as f32 * 50.0,
                    ),
                    Vec2::new(105.0, 24.0),
                )
            })
            .collect::<Vec<_>>();
        let viewport = Vec2::new(900.0, 650.0);
        let blocked = [Region::at(Vec2::ZERO, Vec2::new(240.0, 650.0))];
        let a = place_labels(&candidates, viewport, &blocked);
        assert!(!a.is_empty());
        assert!(a.len() <= MAX_LABELS);
        assert_eq!(a, place_labels(&candidates, viewport, &blocked));
        for (i, (_, region)) in a.iter().enumerate() {
            assert!(region.inside(viewport));
            assert!(!region.overlaps(blocked[0]));
            assert!(
                a.iter()
                    .skip(i + 1)
                    .all(|(_, other)| !region.overlaps(*other))
            );
        }
    }
    #[test]
    fn geographic_labels_reject_bad_or_offscreen_anchors_and_tiny_viewports() {
        let size = Vec2::new(110.0, 24.0);
        for point in [
            Vec2::splat(f32::NAN),
            Vec2::new(-1.0, 100.0),
            Vec2::new(901.0, 100.0),
        ] {
            assert!(place_labels(&[(0, point, size)], Vec2::new(900.0, 650.0), &[]).is_empty());
        }
        assert!(place_labels(&[(0, Vec2::ONE, size)], Vec2::splat(2.0), &[]).is_empty());
        assert_eq!(bounded_name(&"é".repeat(60)).chars().count(), 30);
    }
    #[test]
    fn geographic_labels_ui_scale_preserves_logical_layout() {
        for scale in [0.75, 1.0, 1.5, 2.0] {
            let context = UiScaleContext::new(Vec2::new(1000.0, 700.0) * scale, scale);
            let point = context
                .screen_to_ui(Vec2::new(500.0, 350.0) * scale)
                .unwrap();
            let placed = place_labels(
                &[(0, point, Vec2::new(100.0, 24.0))],
                context.logical_size(),
                &[],
            );
            assert_eq!(
                placed[0].1,
                Region::at(Vec2::new(450.0, 359.0), Vec2::new(100.0, 24.0))
            );
        }
    }
}
