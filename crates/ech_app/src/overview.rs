use crate::{
    generated_mesh::{GeneratedGeometry, ManagedMeshChange, ManagedMeshLayer, MeshData},
    map_layout::micro_hex_center_xz,
    session::{ImportedTerrain, SessionAppExt},
    terrain::elevation_to_world_height,
};
use bevy::prelude::*;
/// Client-local representation, independent of authoritative unit identities.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum RepresentationLevel {
    #[default]
    Tactical,
    Formations,
    Macro,
}

/// Client-local view policy. Automatic transitions never move the camera.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum ViewOverride {
    #[default]
    Auto,
    Macro,
    Formations,
    Micro,
}

/// Effective command grouping, independent of the three drawing layers.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum ZoomTier {
    #[default]
    Tactical,
    Regiment,
    Division,
    Corps,
    Regional,
}

impl ZoomTier {
    /// Each boundary is wider than the density adjustment. A pan or one
    /// extra stack cannot repeatedly flip between levels at a fixed scale.
    fn auto(self, pixels: f32) -> Self {
        use ZoomTier::*;
        const BANDS: [(ZoomTier, ZoomTier, f32, f32); 4] = [
            (Tactical, Regiment, 72., 84.),
            (Regiment, Division, 53., 60.),
            (Division, Corps, 36., 41.),
            (Corps, Regional, 23., 27.),
        ];
        let mut tier = self;
        for (near, far, enter, _) in BANDS {
            if tier == near && pixels <= enter {
                tier = far;
            }
        }
        for (near, far, _, exit) in BANDS.into_iter().rev() {
            if tier == far && pixels >= exit {
                tier = near;
            }
        }
        tier
    }
}

#[derive(Resource, Default)]
pub(crate) struct Overview {
    /// Compatibility flag for geographical macro boundaries and tint.
    pub(crate) enabled: bool,
    pub(crate) level: RepresentationLevel,
    pub(crate) terrain_only: bool,
    pub(crate) zoom_tier: ZoomTier,
    pub(crate) view_override: ViewOverride,
}
impl Overview {
    pub(crate) fn toggle(&mut self) {
        self.view_override = match self.view_override {
            ViewOverride::Auto => ViewOverride::Macro,
            ViewOverride::Macro => ViewOverride::Formations,
            ViewOverride::Formations => ViewOverride::Micro,
            ViewOverride::Micro => ViewOverride::Auto,
        };
        self.resolve(None);
    }

    pub(crate) fn force_micro(&mut self) {
        self.view_override = ViewOverride::Micro;
        self.resolve(None);
    }

    pub(crate) fn formations(&self) -> bool {
        self.level == RepresentationLevel::Formations
    }

    pub(crate) fn tier(&self) -> ZoomTier {
        self.zoom_tier
    }

    pub(crate) fn shows_physical_hqs(&self) -> bool {
        !self.enabled
    }

    /// At higher operational tiers keep occupied HQ-only locations discoverable
    /// without adding a second face for every mixed Battalion/HQ location.
    pub(crate) fn only_isolated_hqs(&self) -> bool {
        matches!(self.tier(), ZoomTier::Division | ZoomTier::Corps)
    }

    /// An explicit zoom request must leave automatic wheel transitions available.
    pub(crate) fn zoom_micro(&mut self) {
        if self.view_override == ViewOverride::Auto {
            self.resolve(Some(f32::MAX));
        } else {
            self.force_micro();
        }
    }

    pub(crate) fn label(&self) -> &'static str {
        match (self.view_override, self.tier()) {
            (ViewOverride::Auto, ZoomTier::Tactical) => "Auto - Tactical",
            (ViewOverride::Auto, ZoomTier::Regiment) => "Auto - Regiment",
            (ViewOverride::Auto, ZoomTier::Division) => "Auto - Division",
            (ViewOverride::Auto, ZoomTier::Corps) => "Auto - Corps",
            (ViewOverride::Auto, ZoomTier::Regional) => "Auto - Regional",
            (ViewOverride::Macro, _) => "Macro totals",
            (ViewOverride::Formations, _) => "Formations",
            (ViewOverride::Micro, _) => "Tactical",
        }
    }

    fn resolve(&mut self, projected_hex_size: Option<f32>) {
        self.zoom_tier = match self.view_override {
            ViewOverride::Macro => ZoomTier::Regional,
            ViewOverride::Formations => ZoomTier::Regiment,
            ViewOverride::Micro => ZoomTier::Tactical,
            ViewOverride::Auto => projected_hex_size
                .filter(|size| size.is_finite() && *size > 0.0)
                .map_or(self.zoom_tier, |pixels| self.zoom_tier.auto(pixels)),
        };
        self.level = match self.zoom_tier {
            ZoomTier::Tactical => RepresentationLevel::Tactical,
            ZoomTier::Regiment | ZoomTier::Division | ZoomTier::Corps => {
                RepresentationLevel::Formations
            }
            ZoomTier::Regional => RepresentationLevel::Macro,
        };
        self.enabled = self.level == RepresentationLevel::Macro;
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, SystemSet)]
pub(crate) struct OverviewResolved;
#[derive(Component)]
pub(crate) struct MacroBoundary;
#[derive(Component)]
pub(crate) struct TerrainPanel;
pub(crate) struct OverviewPlugin;
impl Plugin for OverviewPlugin {
    fn build(&self, app: &mut App) {
        app.init_session_resource::<Overview>()
            .add_session_systems(Startup, setup)
            .add_session_systems(
                PostUpdate,
                update
                    .after(bevy::camera::CameraUpdateSystems)
                    .after(bevy::transform::TransformSystems::Propagate)
                    .before(crate::selection::PointerUiGeometryResolved)
                    .in_set(OverviewResolved),
            )
            .add_session_systems(
                PostUpdate,
                panels.after(crate::selection::SelectionResolved),
            );
    }
}
fn setup(
    mut commands: Commands,
    imported: Res<ImportedTerrain>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    theme: Res<crate::ui_theme::OperationalUiTheme>,
    font: Res<crate::oob_panel::BrowserFont>,
) {
    let Some(data) = &imported.0 else {
        return;
    };
    let mut geometry = MeshData::default();
    for (&coord, cell) in &data.cells {
        let Some(neighbours) = coord.checked_neighbours() else {
            continue;
        };
        for other in neighbours {
            let neighbour = data.cells.get(&other);
            if neighbour.is_some_and(|n| n.macro_id == cell.macro_id)
                || (neighbour.is_some() && coord > other)
            {
                continue;
            }
            let center = micro_hex_center_xz(coord);
            let across = (micro_hex_center_xz(other) - center).normalize();
            let mid = (center + micro_hex_center_xz(other)) * 0.5;
            let tangent = Vec2::new(-across.y, across.x) * 0.5;
            let width = across * 0.054;
            let height = data
                .map
                .get(coord)
                .map(|t| elevation_to_world_height(t.elevation()))
                .unwrap_or(0.0)
                .max(
                    data.map
                        .get(other)
                        .map(|t| elevation_to_world_height(t.elevation()))
                        .unwrap_or(0.0),
                )
                + 0.075;
            let base = geometry.positions.len() as u32;
            for point in [
                mid - tangent - width,
                mid - tangent + width,
                mid + tangent + width,
                mid + tangent - width,
            ] {
                geometry.positions.push([point.x, height, point.y]);
                geometry.normals.push([0.0, 1.0, 0.0]);
            }
            geometry
                .indices
                .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }
    let mut layer = ManagedMeshLayer::default();
    if let ManagedMeshChange::Spawn(mesh) =
        layer.apply(GeneratedGeometry::from_mesh_data(geometry), &mut meshes)
    {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: Color::srgba(0.85, 0.79, 0.60, 0.63),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                cull_mode: None,
                ..default()
            })),
            Transform::default(),
            Visibility::Hidden,
            MacroBoundary,
        ));
    }
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(12),
                top: px(264),
                width: px(238),
                padding: UiRect::all(px(8)),
                flex_direction: FlexDirection::Column,
                overflow: Overflow::scroll_y(),
                ..default()
            },
            TerrainPanel,
            crate::hud::HudPanel::TerrainLegend,
            ScrollPosition::default(),
            GlobalZIndex(crate::ui_theme::PERSISTENT_PANEL_Z),
            BackgroundColor(theme.panel_background),
            crate::ui_theme::UiPointerSurface,
        ))
        .with_children(|root| {
            root.spawn((
                Text::new(if data.metadata["candidate"]["scenario_version"] == 3 {"NORTHERN ITALY V3 | modern"} else if data.candidate_data.is_some() {"ITALY CANDIDATE | modern"} else {"TERRAIN V2 | modern / experimental"}),
                TextFont {
                    font: font.0.clone().into(),
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
            ));
            let legend = [
                ("Open / grass / shrub", crate::terrain::hybrid_terrain_color(0, 0.0)),
                ("Farmland fraction", crate::terrain::hybrid_terrain_color(0, 1.0)),
                ("Forest", crate::terrain::hybrid_terrain_color(3, 0.0)),
                ("Wetland", crate::terrain::hybrid_terrain_color(6, 0.0)),
                ("Bare / rocky", crate::terrain::hybrid_terrain_color(9, 0.0)),
                ("Town / light urban", crate::terrain::hybrid_terrain_color(12, 0.0)),
                ("City / dense urban", crate::terrain::hybrid_terrain_color(15, 0.0)),
                ("Water", crate::terrain::hybrid_terrain_color(18, 0.0)),
                ("Snow / ice", crate::terrain::hybrid_terrain_color(19, 0.0)),
            ];
            for (label, color) in legend {
                root.spawn((Node {
                    column_gap: px(8),
                    align_items: AlignItems::Center,
                    flex_shrink: 0.,
                    ..default()
                },))
                    .with_children(|row| {
                        row.spawn((
                            Node {
                                width: px(10),
                                height: px(10),
                                ..default()
                            },
                            BackgroundColor(color),
                        ));
                        row.spawn((
                            Text::new(label),
                            TextFont {
                                font: font.0.clone().into(),
                                font_size: FontSize::Px(12.0),
                                ..default()
                            },
                            TextColor(theme.text),
                        ));
                    });
            }
            root.spawn((
                Text::new(
                    if data.candidate_data.is_some() {
                        format!("Shade: plains / hills / mountains\nGold: loaded macro membership\nCyan: river sides; {} unresolved\nGMTED / ESA / GHSL / GSHHG\nHydroRIVERS / GeoNames\nPopulation: 2020 unscaled",
                            data.rivers.metadata["unresolved_edges"].as_array().map_or(0,Vec::len))
                    } else {format!(
                        "Shade: plains / hills / mountains\nGold: stored macro membership\n{}\nESA / Copernicus / \u{00a9} OSM contributors",
                        if data.rivers.warning.is_some() {
                            "River overlay unavailable"
                        } else {
                            "Cyan: fitted rivers (display only)"
                        }
                    )},
                ),
                TextFont {
                    font: font.0.clone().into(),
                    font_size: FontSize::Px(11.0),
                    ..default()
                },
            ));
        });
}
fn update(
    mut overview: ResMut<Overview>,
    mut boundaries: Query<&mut Visibility, With<MacroBoundary>>,
    cameras: Query<
        (
            &Camera,
            &GlobalTransform,
            Option<&crate::camera::OperationalCamera>,
        ),
        With<Camera3d>,
    >,
    cache: Option<Res<crate::macro_units::MacroUnitCache>>,
    ui_scale: Option<Res<bevy::ui::UiScale>>,
) {
    let size = cameras
        .single()
        .ok()
        .and_then(|(camera, transform, controller)| {
            // A camera-relative anchor stays inside the clip range after long pans.
            // Orthographic projected size is independent of this sample position.
            let anchor = transform.translation() + transform.forward() * 10.0;
            let origin = camera.world_to_viewport(transform, anchor).ok()?;
            let diameter = [Vec3::X, Vec3::Z]
                .into_iter()
                .filter_map(|axis| {
                    camera
                        .world_to_viewport(
                            transform,
                            anchor + axis * crate::map_layout::HEX_SIDE * 2.0,
                        )
                        .ok()
                        .map(|edge| edge.distance(origin))
                })
                .fold(0.0_f32, f32::max);
            // Cached regional density near the camera is independent of the
            // chosen tier. Never feed rendered face counts back into the policy.
            let pressure = controller
                .zip(cache.as_deref())
                .map_or(0., |(camera, cache)| cache.density_at(camera.target_xz()));
            Some(
                diameter * (1. - 0.08 * pressure)
                    / ui_scale.as_deref().map_or(1.0, |scale| scale.0),
            )
        });
    let before = overview.tier();
    // Do not mark this resource changed every idle frame.
    overview.bypass_change_detection().resolve(size);
    if before != overview.tier() {
        overview.set_changed();
    }
    for mut v in &mut boundaries {
        let desired = if overview.enabled {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *v != desired {
            *v = desired;
        }
    }
}

fn panels(
    hud: Option<Res<crate::hud::HudLayout>>,
    front: Res<crate::frontline::FrontLineToolState>,
    mut panels: Query<&mut Visibility, With<TerrainPanel>>,
) {
    if hud.is_some() {
        return;
    }
    for mut panel in &mut panels {
        *panel = if front.selected_order().is_some() {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overview_hierarchical_zoom_hysteresis_and_manual_overrides() {
        use ZoomTier::*;
        let mut view = Overview::default();
        for (size, expected) in [
            (100., Tactical),
            (72., Regiment),
            (80., Regiment),
            (53., Division),
            (59., Division),
            (36., Corps),
            (40., Corps),
            (23., Regional),
            (26., Regional),
            (27., Corps),
            (41., Division),
            (60., Regiment),
            (84., Tactical),
            (5., Regional),
            (150., Tactical),
        ] {
            view.resolve(Some(size));
            assert_eq!(view.tier(), expected);
            assert_eq!(view.shows_physical_hqs(), expected != Regional);
            assert_eq!(
                view.only_isolated_hqs(),
                matches!(expected, Division | Corps)
            );
            assert_eq!(view.enabled, expected == Regional);
        }
        view.toggle();
        view.resolve(Some(100.));
        assert_eq!(view.level, RepresentationLevel::Macro);
        view.toggle();
        view.resolve(Some(2.));
        assert_eq!(view.level, RepresentationLevel::Formations);
        view.toggle();
        view.resolve(Some(2.));
        assert_eq!(view.level, RepresentationLevel::Tactical);
        view.toggle();
        view.resolve(Some(2.));
        assert_eq!(view.level, RepresentationLevel::Macro);
        assert_eq!(view.view_override, ViewOverride::Auto);
        view.force_micro();
        assert_eq!(view.level, RepresentationLevel::Tactical);
    }

    #[test]
    fn overview_wheel_detents_reach_every_tier_in_both_directions() {
        use ZoomTier::*;
        let settings = crate::camera::OperationalCameraSettings::default();
        for (height, ui) in [(720., 1.25), (1080., 1.), (1440., 1.25), (2160., 1.)] {
            for density in [1., 0.92] {
                let mut view = Overview::default();
                let mut scale = settings.minimum_zoom_scale;
                let mut visited = Vec::new();
                for direction in [1., -1.] {
                    for _ in 0..40 {
                        let diameter = height * 2. / (settings.viewport_height * scale * ui);
                        view.resolve(Some(diameter * density));
                        if visited.last() != Some(&view.tier()) {
                            visited.push(view.tier());
                        }
                        scale = (scale * (direction * settings.mouse_wheel_line_sensitivity).exp())
                            .clamp(settings.minimum_zoom_scale, 5.);
                    }
                }
                assert_eq!(
                    visited,
                    [
                        Tactical, Regiment, Division, Corps, Regional, Corps, Division, Regiment,
                        Tactical
                    ]
                );
            }
        }
    }

    #[test]
    fn overview_zoom_micro_preserves_auto_and_explicit_overrides() {
        let mut view = Overview::default();
        view.resolve(Some(10.));
        view.zoom_micro();
        assert_eq!(view.view_override, ViewOverride::Auto);
        assert_eq!(view.tier(), ZoomTier::Tactical);
        view.resolve(Some(10.));
        assert_eq!(view.tier(), ZoomTier::Regional);
        view.toggle();
        view.zoom_micro();
        assert_eq!(view.view_override, ViewOverride::Micro);
    }

    #[test]
    fn overview_invalid_projection_preserves_current_auto_level() {
        let mut view = Overview::default();
        for size in [None, Some(0.0), Some(-1.0), Some(f32::NAN)] {
            view.resolve(size);
            assert_eq!(view.level, RepresentationLevel::Tactical);
        }
        view.resolve(Some(40.));
        view.resolve(None);
        assert_eq!(view.level, RepresentationLevel::Formations);
    }

    #[test]
    fn overview_labels_and_repeated_transitions() {
        let mut view = Overview::default();
        for _ in 0..20 {
            view.resolve(Some(100.));
            assert_eq!(view.label(), "Auto - Tactical");
            view.resolve(Some(40.));
            assert_eq!(view.label(), "Auto - Division");
            view.resolve(Some(10.));
            assert_eq!(view.label(), "Auto - Regional");
        }
        view.toggle();
        assert_eq!(view.label(), "Macro totals");
        view.toggle();
        assert_eq!(view.label(), "Formations");
        view.toggle();
        assert_eq!(view.label(), "Tactical");
        view.toggle();
        assert_eq!(view.label(), "Auto - Tactical");
    }
}
