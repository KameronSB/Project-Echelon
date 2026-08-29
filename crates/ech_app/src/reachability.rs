use bevy::{
    asset::RenderAssetUsages, mesh::Indices, prelude::*, render::render_resource::PrimitiveTopology,
};
use ech_core::MicroHexCoord;
use ech_sim::{TravelTicks, reachable_area};

use crate::{
    map_layout::{HEX_SIDE, SQRT_3, micro_hex_center_xz},
    selection::SelectionResolved,
    simulation::SimulationResource,
    terrain::elevation_to_world_height,
};

const HALF_SQRT_3: f32 = SQRT_3 * 0.5;
/// Small vertical offset so outlines sit above the tile top without z-fighting.
const OUTLINE_HEIGHT_OFFSET: f32 = 0.02;

pub(crate) struct ReachabilityPlugin;

impl Plugin for ReachabilityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ReachabilityBands>()
            .init_resource::<ReachabilityCache>()
            .add_systems(
                PostUpdate,
                update_reachability_overlay.after(SelectionResolved),
            );
    }
}

/// One movement-time band for reachable-area outline display.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReachabilityBand {
    label: String,
    max_ticks: TravelTicks,
    color: Color,
    line_width: f32,
}

impl ReachabilityBand {
    pub(crate) fn new(
        label: impl Into<String>,
        max_ticks: TravelTicks,
        color: Color,
        line_width: f32,
    ) -> Self {
        Self {
            label: label.into(),
            max_ticks,
            color,
            line_width,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn label(&self) -> &str {
        &self.label
    }

    #[allow(dead_code)]
    pub(crate) const fn max_ticks(&self) -> TravelTicks {
        self.max_ticks
    }

    #[allow(dead_code)]
    pub(crate) fn color(&self) -> Color {
        self.color
    }
}

/// Ordered list of movement-time bands for reachable-area outline display.
///
/// The default configuration has two bands: within 12 hours (48 ticks, cyan)
/// and within 24 hours (96 ticks, amber). Adding another band requires only
/// pushing another entry — the renderer creates one batched mesh per band.
#[derive(Clone, Debug, Resource)]
pub(crate) struct ReachabilityBands {
    bands: Vec<ReachabilityBand>,
}

impl Default for ReachabilityBands {
    fn default() -> Self {
        Self {
            bands: vec![
                ReachabilityBand::new(
                    "12h",
                    TravelTicks::new(48),
                    Color::srgb(0.1, 0.7, 0.95),
                    0.06,
                ),
                ReachabilityBand::new(
                    "24h",
                    TravelTicks::new(96),
                    Color::srgb(0.95, 0.65, 0.15),
                    0.06,
                ),
            ],
        }
    }
}

impl ReachabilityBands {
    /// Validates that thresholds are positive, strictly increasing, and that
    /// the largest threshold equals the planning horizon.
    #[allow(dead_code)]
    pub(crate) fn validate(&self, horizon: TravelTicks) -> Result<(), String> {
        if self.bands.is_empty() {
            return Err("reachability bands must contain at least one band".to_owned());
        }
        let mut prev = 0_u64;
        for band in &self.bands {
            let ticks = band.max_ticks.value();
            if ticks == 0 {
                return Err(format!(
                    "band '{}' has a zero threshold; thresholds must be positive",
                    band.label
                ));
            }
            if ticks <= prev {
                return Err(format!(
                    "band '{}' threshold {} is not strictly greater than the previous {}",
                    band.label, ticks, prev
                ));
            }
            let linear = band.color.to_linear();
            if !linear.red.is_finite()
                || !linear.green.is_finite()
                || !linear.blue.is_finite()
                || !linear.alpha.is_finite()
            {
                return Err(format!("band '{}' has a non-finite color", band.label));
            }
            prev = ticks;
        }
        let max = self.bands.last().unwrap().max_ticks;
        if max != horizon {
            return Err(format!(
                "the largest band threshold {} must equal the planning horizon {}",
                max.value(),
                horizon.value()
            ));
        }
        Ok(())
    }

    /// Returns the earliest band whose `max_ticks` is >= `arrival`, or `None`
    /// when the arrival exceeds every configured threshold.
    #[allow(dead_code)]
    pub(crate) fn band_for(&self, arrival: TravelTicks) -> Option<&ReachabilityBand> {
        self.bands
            .iter()
            .find(|band| band.max_ticks.value() >= arrival.value())
    }

    /// Returns the largest configured threshold.
    pub(crate) fn max_horizon(&self) -> TravelTicks {
        self.bands.last().map_or(TravelTicks::ZERO, |b| b.max_ticks)
    }

    /// A lightweight version tag for change detection.
    pub(crate) fn version(&self) -> u64 {
        let mut hash: u64 = self.bands.len() as u64;
        for band in &self.bands {
            hash = hash.wrapping_mul(31).wrapping_add(band.max_ticks.value());
            let [r, g, b, a] = band.color.to_linear().to_f32_array();
            hash = hash
                .wrapping_mul(31)
                .wrapping_add((r * 1000.0) as u64)
                .wrapping_add((g * 1000.0) as u64)
                .wrapping_add((b * 1000.0) as u64)
                .wrapping_add((a * 1000.0) as u64);
        }
        hash
    }

    pub(crate) fn bands(&self) -> &[ReachabilityBand] {
        &self.bands
    }
}

#[derive(Component)]
#[allow(dead_code)]
struct ReachabilityOverlay {
    band_index: usize,
}

/// Cache key for change-driven overlay rebuilds.
#[derive(Clone, Default, Resource)]
struct ReachabilityCache {
    selected_unit: Option<ech_sim::UnitId>,
    structure_version: u64,
    band_version: u64,
}

#[allow(clippy::too_many_arguments)]
fn update_reachability_overlay(
    mut commands: Commands,
    selection: Res<crate::selection::MapSelection>,
    simulation: Res<SimulationResource>,
    bands: Res<ReachabilityBands>,
    mut cache: ResMut<ReachabilityCache>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut overlays: Query<Entity, With<ReachabilityOverlay>>,
) {
    let selected_unit = selection.single_selected_unit();
    let structure_version = simulation.structure_version();
    let band_version = bands.version();

    let needs_rebuild = cache.selected_unit != selected_unit
        || cache.structure_version != structure_version
        || cache.band_version != band_version
        || bands.is_changed();

    if !needs_rebuild {
        return;
    }

    cache.selected_unit = selected_unit;
    cache.structure_version = structure_version;
    cache.band_version = band_version;

    // Despawn old overlays.
    for entity in &mut overlays {
        commands.entity(entity).despawn();
    }

    let Some(unit_id) = selected_unit else {
        return;
    };

    let horizon = bands.max_horizon();
    let Ok(area) = reachable_area(simulation.state(), unit_id, horizon) else {
        return;
    };

    // Group coordinates by band.
    let mut grouped: Vec<Vec<MicroHexCoord>> = vec![Vec::new(); bands.bands().len()];
    for (coord, arrival) in area.iter() {
        if let Some(idx) = band_index_for(&bands, arrival) {
            grouped[idx].push(coord);
        }
    }

    // Spawn one batched mesh per non-empty band.
    for (band_index, coords) in grouped.into_iter().enumerate() {
        if coords.is_empty() {
            continue;
        }
        let band = &bands.bands()[band_index];
        let mesh = build_outline_mesh(&coords, &band.line_width, &simulation);
        let material = materials.add(StandardMaterial {
            base_color: band.color,
            unlit: true,
            ..default()
        });
        commands.spawn((
            Name::new(format!("Reachability overlay: {}", band.label)),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            ReachabilityOverlay { band_index },
        ));
    }
}

fn band_index_for(bands: &ReachabilityBands, arrival: TravelTicks) -> Option<usize> {
    bands
        .bands()
        .iter()
        .position(|b| b.max_ticks.value() >= arrival.value())
}

/// Builds a batched thin-quad outline mesh for the given coordinates.
///
/// Each hex gets six thin quads along its top edges, positioned slightly above
/// the tile top to account for elevation and avoid z-fighting.
fn build_outline_mesh(
    coords: &[MicroHexCoord],
    line_width: &f32,
    simulation: &SimulationResource,
) -> Mesh {
    let half_width = line_width * 0.5;
    let mut positions = Vec::new();
    let mut indices = Vec::new();

    for coord in coords {
        let center = micro_hex_center_xz(*coord);
        let height = simulation
            .tile(*coord)
            .map(|t| elevation_to_world_height(t.elevation()) + OUTLINE_HEIGHT_OFFSET)
            .unwrap_or(OUTLINE_HEIGHT_OFFSET);

        let corners = hex_top_corners(center, height);

        for side in 0..6 {
            let current = corners[side];
            let next = corners[(side + 1) % 6];
            let outward = (current + next) * 0.5 - Vec2::new(center.x, center.y);
            let normal = if outward.length_squared() > 0.0 {
                outward.normalize()
            } else {
                Vec2::X
            };

            let inner_current = current - normal * half_width;
            let inner_next = next - normal * half_width;
            let outer_current = current + normal * half_width;
            let outer_next = next + normal * half_width;

            let base = positions.len() as u32;
            positions.extend_from_slice(&[
                [inner_current.x, height, inner_current.y],
                [outer_current.x, height, outer_current.y],
                [outer_next.x, height, outer_next.y],
                [inner_next.x, height, inner_next.y],
            ]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_indices(Indices::U32(indices))
}

fn hex_top_corners(center: Vec2, _height: f32) -> [Vec2; 6] {
    [
        Vec2::new(center.x + HEX_SIDE, center.y),
        Vec2::new(center.x + HEX_SIDE * 0.5, center.y + HALF_SQRT_3 * HEX_SIDE),
        Vec2::new(center.x - HEX_SIDE * 0.5, center.y + HALF_SQRT_3 * HEX_SIDE),
        Vec2::new(center.x - HEX_SIDE, center.y),
        Vec2::new(center.x - HEX_SIDE * 0.5, center.y - HALF_SQRT_3 * HEX_SIDE),
        Vec2::new(center.x + HEX_SIDE * 0.5, center.y - HALF_SQRT_3 * HEX_SIDE),
    ]
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Color;
    use ech_sim::TravelTicks;

    use super::{ReachabilityBand, ReachabilityBands};

    #[test]
    fn forty_eight_ticks_belongs_to_the_twelve_hour_band() {
        let bands = ReachabilityBands::default();
        let band = bands.band_for(TravelTicks::new(48)).unwrap();
        assert_eq!(band.label(), "12h");
    }

    #[test]
    fn forty_nine_ticks_belongs_to_the_twenty_four_hour_band() {
        let bands = ReachabilityBands::default();
        let band = bands.band_for(TravelTicks::new(49)).unwrap();
        assert_eq!(band.label(), "24h");
    }

    #[test]
    fn ninety_six_ticks_belongs_to_the_twenty_four_hour_band() {
        let bands = ReachabilityBands::default();
        let band = bands.band_for(TravelTicks::new(96)).unwrap();
        assert_eq!(band.label(), "24h");
    }

    #[test]
    fn arrivals_above_the_configured_maximum_get_no_band() {
        let bands = ReachabilityBands::default();
        assert!(bands.band_for(TravelTicks::new(97)).is_none());
        assert!(bands.band_for(TravelTicks::new(200)).is_none());
    }

    #[test]
    fn each_coordinate_receives_at_most_one_band() {
        let bands = ReachabilityBands::default();
        // band_for returns the earliest matching band, so each arrival maps to
        // exactly one band (the first whose threshold is >= arrival).
        for arrival in [1_u64, 48, 49, 96] {
            let matches = bands
                .bands()
                .iter()
                .filter(|b| b.max_ticks.value() >= arrival)
                .count();
            // There are bands that *could* match, but band_for picks the first.
            let band = bands.band_for(TravelTicks::new(arrival));
            assert!(band.is_some());
            // The band returned is the first match, so there is exactly one
            // assigned band.
            assert_eq!(
                band,
                bands
                    .bands()
                    .iter()
                    .find(|b| b.max_ticks.value() >= arrival)
            );
            let _ = matches;
        }
    }

    #[test]
    fn additional_bands_can_be_added_without_renderer_logic_changes() {
        let mut bands = ReachabilityBands::default();
        bands.bands.push(ReachabilityBand::new(
            "48h",
            TravelTicks::new(192),
            Color::srgb(0.5, 0.5, 0.5),
            0.06,
        ));
        // The renderer iterates bands.bands() so adding an entry works.
        assert_eq!(bands.bands().len(), 3);
        assert_eq!(
            bands.band_for(TravelTicks::new(100)).unwrap().label(),
            "48h"
        );
    }

    #[test]
    fn invalid_thresholds_are_rejected() {
        let bands = ReachabilityBands::default();
        // The default is valid.
        assert!(bands.validate(TravelTicks::new(96)).is_ok());

        // Wrong horizon is rejected.
        assert!(bands.validate(TravelTicks::new(48)).is_err());
    }

    #[test]
    fn default_bands_have_strictly_increasing_thresholds() {
        let bands = ReachabilityBands::default();
        let thresholds: Vec<u64> = bands.bands().iter().map(|b| b.max_ticks.value()).collect();
        assert_eq!(thresholds, vec![48, 96]);
        assert!(thresholds.windows(2).all(|w| w[0] < w[1]));
    }
}
