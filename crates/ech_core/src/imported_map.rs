//! Validated sparse ECHMAP01/ECHMAP02 import. Source IDs are identities, never vector indexes.
#[path = "imported_map_v2.rs"]
mod v2;
pub use v2::{Cell as HybridCell, Macro as ImportedMacro};

use crate::{Elevation, MicroHexCoord, MicroHexMap, MicroHexTile, TerrainClass};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Cheap package identity for a scenario catalogue. This proves declared
/// versions only; `ImportedMap::load` still validates the complete map on Start.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImportedPackageIdentity {
    pub map_format: String,
    pub map_version: u64,
    pub candidate_schema_version: Option<u64>,
    pub candidate_scenario_version: Option<u64>,
}

impl ImportedPackageIdentity {
    pub fn read(directory: &Path) -> Result<Self, String> {
        use std::io::Read;
        let file = std::fs::File::open(directory.join("northern_italy_metadata.json"))
            .map_err(|error| format!("Required map metadata unavailable: {error}"))?;
        let mut bytes = Vec::new();
        file.take(256 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("Cannot read map metadata: {error}"))?;
        if bytes.len() > 256 * 1024 {
            return Err("Map metadata exceeds the catalogue's 256 KiB limit".into());
        }
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Invalid map metadata: {error}"))?;
        Ok(Self {
            map_format: value["format"].as_str().ok_or("Missing map format")?.into(),
            map_version: value["version"].as_u64().ok_or("Missing map version")?,
            candidate_schema_version: value["candidate"]["schema_version"].as_u64(),
            candidate_scenario_version: value["candidate"]["scenario_version"].as_u64(),
        })
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LandCover {
    Built,
    Farmland,
    Forest,
    GrassShrub,
    Wetland,
    Water,
    Bare,
    Snow,
}
impl LandCover {
    pub const ALL: [Self; 8] = [
        Self::Built,
        Self::Farmland,
        Self::Forest,
        Self::GrassShrub,
        Self::Wetland,
        Self::Water,
        Self::Bare,
        Self::Snow,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::Built => "Built-up",
            Self::Farmland => "Farmland",
            Self::Forest => "Forest",
            Self::GrassShrub => "Grass / shrub",
            Self::Wetland => "Wetland",
            Self::Water => "Water",
            Self::Bare => "Bare ground",
            Self::Snow => "Snow / ice",
        }
    }
}
/// Unmodified attributes, including unsupported infrastructure presence classes.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportedCell {
    pub global_id: u32,
    pub macro_id: u32,
    pub mean_m: i16,
    pub min_m: i16,
    pub max_m: i16,
    pub relief_m: u16,
    pub cover: [u8; 8],
    pub road: u8,
    pub rail: u8,
    pub river: u8,
    pub flags: u16,
    /// Exact source measurements and hybrid components, present for ECHMAP02.
    pub hybrid: Option<HybridCell>,
}
impl ImportedCell {
    /// Greatest quantized fraction, ties in stored channel order. Empty cover is bare.
    pub fn land_cover(&self) -> LandCover {
        if self.cover == [0; 8] {
            return LandCover::Bare;
        }
        let mut best = 0;
        for i in 1..8 {
            if self.cover[i] > self.cover[best] {
                best = i;
            }
        }
        LandCover::ALL[best]
    }
    pub fn mean_elevation_m(&self) -> f64 {
        self.hybrid
            .as_ref()
            .map_or(f64::from(self.mean_m), |cell| cell.elev_mean_m)
    }
    pub fn terrain_label(&self) -> &'static str {
        self.hybrid.as_ref().map_or_else(
            || self.land_cover().label(),
            |cell| v2::TERRAIN_LABELS[usize::from(cell.terrain_id)],
        )
    }
    pub fn terrain(&self) -> TerrainClass {
        if let Some(cell) = &self.hybrid {
            // Existing gameplay remains relief-based; source display components are retained.
            // V2 uses finer relief thresholds. Altitude alone never makes a gameplay mountain.
            return if cell.relief_m >= 500.0 {
                TerrainClass::Mountains
            } else if cell.relief_m >= 180.0 {
                TerrainClass::Hills
            } else {
                TerrainClass::Plains
            };
        }
        match self.relief_m {
            0..=299 => TerrainClass::Plains,
            300..=899 => TerrainClass::Hills,
            _ => TerrainClass::Mountains,
        }
    }
}
#[derive(Clone, Debug)]
pub struct ImportedMap {
    pub map: MicroHexMap,
    pub cells: BTreeMap<MicroHexCoord, ImportedCell>,
    pub macros: BTreeMap<u32, Vec<MicroHexCoord>>,
    /// V2 local macro indices resolve to stable signed lattice identities here.
    pub macro_details: BTreeMap<u32, ImportedMacro>,
    pub metadata: Value,
    /// Required descriptive observations only for the separate candidate schema.
    pub candidate_data: Option<crate::candidate_data::CandidateData>,
    /// Optional legacy display edges; candidate shared-side topology is mandatory.
    pub rivers: crate::imported_rivers::ImportedRivers,
    pub origin_row: i32,
    pub origin_col: i32,
}
/// Convert the pointy-top odd-r south-origin grid to stable local axial IDs.
/// North increases `q`; east decreases `r`. Translation keeps local integers
/// small. The presentation layer alone embeds these IDs in the Bevy XZ plane.
pub fn local_coordinate(row: i32, col: i32, origin_row: i32, origin_col: i32) -> MicroHexCoord {
    MicroHexCoord::new(
        row - origin_row,
        -(col + (row + 1).div_euclid(2)) + origin_col + (origin_row + 1).div_euclid(2),
    )
}
fn u32_at(b: &[u8], p: usize) -> u32 {
    u32::from_le_bytes(b[p..p + 4].try_into().expect("validated record bounds"))
}
fn u16_at(b: &[u8], p: usize) -> u16 {
    u16::from_le_bytes([b[p], b[p + 1]])
}
fn f64_at(b: &[u8], p: usize) -> f64 {
    f64::from_le_bytes(b[p..p + 8].try_into().expect("validated header bounds"))
}
fn number(v: &Value, key: &str) -> Result<u32, String> {
    v[key]
        .as_u64()
        .and_then(|n| n.try_into().ok())
        .ok_or_else(|| format!("metadata: invalid {key}"))
}
impl ImportedMap {
    /// Export the loaded lattice, including exact corners and the runtime neighbour
    /// order, for cross-language checks. This never constructs a new grid or parent.
    pub fn grid_contract(&self) -> Result<Value, String> {
        let offsets = [(1_i64, 1_i64), (0, 2), (-1, 1), (-1, -1), (0, -2), (1, -1)];
        let mut cells = Vec::with_capacity(self.cells.len());
        for (&coord, cell) in &self.cells {
            let hybrid = cell
                .hybrid
                .as_ref()
                .ok_or("grid contract requires ECHMAP02")?;
            let x = 2 * i64::from(hybrid.col) + i64::from(hybrid.row & 1);
            let y = 3 * i64::from(hybrid.row);
            let corners = offsets.map(|(dx, dy)| [x + dx, y + dy]);
            let neighbors = coord.checked_neighbours().ok_or("grid coordinate overflow")?.map(|n| {
                serde_json::json!({"q": n.q(), "r": n.r(), "global_id": self.cells.get(&n).map(|c| c.global_id)})
            });
            cells.push(serde_json::json!({
                "global_id": cell.global_id, "macro_id": cell.macro_id,
                "row": hybrid.row, "col": hybrid.col, "q": coord.q(), "r": coord.r(),
                "center_x_m": hybrid.center_x_m, "center_y_m": hybrid.center_y_m,
                "longitude": hybrid.longitude, "latitude": hybrid.latitude,
                "corners": corners, "neighbors": neighbors
            }));
        }
        cells.sort_by_key(|v| v["global_id"].as_u64());
        Ok(serde_json::json!({
            "schema_version": 1, "grid": self.metadata["grid"],
            "origin_row": self.origin_row, "origin_col": self.origin_col,
            "neighbor_axial_deltas": [[1,0],[0,1],[-1,1],[-1,0],[0,-1],[1,-1]],
            "corner_offsets": offsets, "side_names": ["NE","NW","W","SW","SE","E"],
            "cells": cells
        }))
    }

    pub fn load(directory: &Path) -> Result<Self, String> {
        let read = |name: &str| {
            std::fs::read(directory.join(name))
                .map_err(|e| format!("{}: {e}", directory.join(name).display()))
        };
        let bytes = read("northern_italy.echmap")?;
        let metadata = serde_json::from_slice(&read("northern_italy_metadata.json")?)
            .map_err(|e| format!("metadata: {e}"))?;
        let geometry = serde_json::from_slice(&read("northern_italy_macrohexes.geojson")?)
            .map_err(|e| format!("macro geometry: {e}"))?;
        let mut map = Self::decode(&bytes, metadata, &geometry)?;
        if bytes.starts_with(b"ECHMAP02") {
            let json = |name: &str| -> Result<Value, String> {
                serde_json::from_slice(&read(name)?).map_err(|e| format!("{name}: {e}"))
            };
            v2::validate_sidecars(
                &map,
                &json("macro_membership.json")?,
                &json("terrain_catalogue.json")?,
                &json("terrain_rules_used.json")?,
            )?;
        }
        map.rivers = if !map.metadata["candidate"].is_null() {
            if map.metadata["candidate"]["schema_version"] != 1 {
                return Err("unsupported Northern Italy candidate schema".into());
            }
            map.candidate_data = Some(crate::candidate_data::CandidateData::load(directory, &map)?);
            crate::imported_rivers::ImportedRivers::load_candidate(directory, &map)?
        } else {
            crate::imported_rivers::ImportedRivers::load_optional(directory, &map)
        };
        Ok(map)
    }
    pub fn decode(bytes: &[u8], metadata: Value, geometry: &Value) -> Result<Self, String> {
        if bytes.starts_with(b"ECHMAP02") {
            return v2::import(bytes, metadata, geometry);
        }
        let fail = |reason: &str| Err(format!("Northern Italy ECHMAP01: {reason}"));
        if bytes.len() < 116 || &bytes[..8] != b"ECHMAP01" {
            return fail("invalid or truncated header");
        }
        if u32_at(bytes, 8) != 1 || u32_at(bytes, 12) != 116 || u32_at(bytes, 16) != 32 {
            return fail("unsupported version/header/record size");
        }
        let cols = u32_at(bytes, 20);
        let rows = u32_at(bytes, 24);
        let count = u32_at(bytes, 28);
        let multiplier = u32_at(bytes, 32);
        let macro_cols = u32_at(bytes, 36);
        let macro_rows = u32_at(bytes, 40);
        if cols == 0
            || rows == 0
            || cols > 100_000
            || rows > 100_000
            || multiplier != 4
            || macro_cols != cols / 4
            || macro_rows != rows.div_ceil(4)
        {
            return fail("invalid global grid dimensions");
        }
        if bytes.len() as u64 != 116 + u64::from(count) * 32 || count == 0 {
            return fail("truncated cell table or trailing bytes");
        }
        if metadata["format"] != "ECHMAP01"
            || number(&metadata, "version")? != 1
            || number(&metadata["region"], "active_micro_hexes")? != count
            || number(&metadata["global_grid"], "columns")? != cols
            || number(&metadata["global_grid"], "rows")? != rows
            || number(&metadata["binary"], "header_size_bytes")? != 116
            || number(&metadata["binary"], "record_size_bytes")? != 32
            || metadata["binary"]["endianness"] != "little"
            || number(&metadata["macro_grid"], "columns")? != macro_cols
            || number(&metadata["macro_grid"], "side_multiplier")? != multiplier
        {
            return fail("metadata/header mismatch");
        }
        let keys = [
            ("region", "centre_latitude_deg"),
            ("region", "centre_longitude_deg"),
            ("region", "width_m"),
            ("region", "height_m"),
            ("global_grid", "projected_micro_side_m"),
            ("global_grid", "true_scale_latitude_deg"),
            ("global_grid", "minimum_latitude_deg"),
            ("global_grid", "maximum_latitude_deg"),
            ("global_grid", "earth_radius_m"),
        ];
        for (i, (group, key)) in keys.iter().enumerate() {
            let x = f64_at(bytes, 44 + 8 * i);
            if !x.is_finite() || metadata[group][key].as_f64() != Some(x) {
                return fail("projection metadata mismatch");
            }
        }
        let side = f64_at(bytes, 76);
        let radius = f64_at(bytes, 108);
        let k = f64_at(bytes, 84).to_radians().cos();
        if side <= 0.0 || radius <= 0.0 || k <= 0.0 {
            return fail("invalid projection scale");
        }
        if !(-85.0..85.0).contains(&f64_at(bytes, 44))
            || f64_at(bytes, 60) <= 0.0
            || f64_at(bytes, 68) <= 0.0
            || f64_at(bytes, 92) <= -90.0
            || f64_at(bytes, 100) >= 90.0
            || f64_at(bytes, 92) >= f64_at(bytes, 100)
        {
            return fail("invalid geographic bounds");
        }
        let xmin = -std::f64::consts::PI * radius * k;
        let ymin = radius
            * k
            * (std::f64::consts::FRAC_PI_4 + f64_at(bytes, 92).to_radians() / 2.0)
                .tan()
                .ln();
        let mut polygons = BTreeMap::new();
        for feature in geometry["features"]
            .as_array()
            .ok_or("missing macro features")?
        {
            let id = number(&feature["properties"], "macro_id")?;
            if id >= macro_cols * macro_rows || feature["geometry"]["type"] != "Polygon" {
                return fail("invalid macro geometry identity/type");
            }
            let ring = feature["geometry"]["coordinates"][0]
                .as_array()
                .ok_or("invalid macro polygon")?;
            if ring.len() != 7 || ring.first() != ring.last() {
                return fail("macro polygon is not a closed hexagon");
            }
            let cx = xmin
                + (id % macro_cols) as f64 * 3f64.sqrt() * side * 4.0
                + (id / macro_cols % 2) as f64 * 3f64.sqrt() * side * 2.0;
            let cy = ymin + (id / macro_cols) as f64 * 1.5 * side * 4.0;
            let mut points = Vec::new();
            for (i, point) in ring.iter().take(6).enumerate() {
                let lon = point[0].as_f64().ok_or("invalid macro longitude")?;
                let lat = point[1].as_f64().ok_or("invalid macro latitude")?;
                let x = radius * k * lon.to_radians();
                let y = radius
                    * k
                    * (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0)
                        .tan()
                        .ln();
                let angle = (30.0 + 60.0 * i as f64).to_radians();
                if !x.is_finite()
                    || !y.is_finite()
                    || (x - cx - side * 4.0 * angle.cos()).abs() > 0.02
                    || (y - cy - side * 4.0 * angle.sin()).abs() > 0.02
                {
                    return fail("macro geometry does not match stored grid");
                }
                points.push((x, y));
            }
            if polygons.insert(id, points).is_some() {
                return fail("duplicate macro ID");
            }
        }
        if polygons.len() != number(&metadata["region"], "parent_macro_hexes")? as usize {
            return fail("macro count mismatch");
        }
        let mut raw = Vec::new();
        let mut ids = BTreeSet::new();
        for b in bytes[116..].as_chunks::<32>().0 {
            let id = u32_at(b, 0);
            let parent = u32_at(b, 4);
            if u64::from(id) >= u64::from(cols) * u64::from(rows) || !ids.insert(id) {
                return fail("duplicate or out-of-bounds global ID");
            }
            let poly = polygons
                .get(&parent)
                .ok_or("missing macro parent geometry")?;
            let row = id / cols;
            let col = id % cols;
            let x = xmin + (col as f64 + (row % 2) as f64 / 2.0) * 3f64.sqrt() * side;
            let y = ymin + row as f64 * 1.5 * side;
            // Same spherical azimuthal-equidistant centre-in-crop test as the writer.
            let lat = 2.0 * (y / (radius * k)).exp().atan() - std::f64::consts::FRAC_PI_2;
            let lat0 = f64_at(bytes, 44).to_radians();
            let dl = x / (radius * k) - f64_at(bytes, 52).to_radians();
            let angle = (lat0.sin() * lat.sin() + lat0.cos() * lat.cos() * dl.cos())
                .clamp(-1.0, 1.0)
                .acos();
            let scale = if angle.abs() < 1e-12 {
                1.0
            } else {
                angle / angle.sin()
            };
            let local_x = radius * scale * lat.cos() * dl.sin();
            let local_y =
                radius * scale * (lat0.cos() * lat.sin() - lat0.sin() * lat.cos() * dl.cos());
            if !local_x.is_finite()
                || !local_y.is_finite()
                || local_x.abs() > f64_at(bytes, 60) / 2.0 + 0.02
                || local_y.abs() > f64_at(bytes, 68) / 2.0 + 0.02
            {
                return fail("cell centre outside regional crop");
            }

            for i in 0..6 {
                let (ax, ay) = poly[i];
                let (bx, by) = poly[(i + 1) % 6];
                if (bx - ax) * (y - ay) - (by - ay) * (x - ax) < -1.0 {
                    return fail("micro centre outside stored macro parent");
                }
            }
            let cell = ImportedCell {
                global_id: id,
                macro_id: parent,
                mean_m: u16_at(b, 8) as i16,
                min_m: u16_at(b, 10) as i16,
                max_m: u16_at(b, 12) as i16,
                relief_m: u16_at(b, 14),
                cover: b[16..24].try_into().map_err(|_| "invalid cover")?,
                road: b[24],
                rail: b[25],
                river: b[26],
                flags: u16_at(b, 27),
                hybrid: None,
            };
            if cell.min_m > cell.mean_m
                || cell.mean_m > cell.max_m
                || i32::from(cell.max_m) - i32::from(cell.min_m) != i32::from(cell.relief_m)
            {
                return fail("invalid elevation range/relief");
            }
            raw.push((cell, (x / (radius * k)).to_degrees(), lat.to_degrees()));
        }
        // Fixed scenario origin: Po valley, leaves both regional crop edges intact.
        let origin_row = 1939;
        let origin_col = 2604;
        let mut result = Self {
            map: MicroHexMap::new(),
            cells: BTreeMap::new(),
            macros: BTreeMap::new(),
            macro_details: BTreeMap::new(),
            metadata,
            rivers: crate::imported_rivers::ImportedRivers::default(),
            candidate_data: None,
            origin_row,
            origin_col,
        };
        for (cell, longitude, latitude) in raw {
            let coord = local_coordinate(
                (cell.global_id / cols) as i32,
                (cell.global_id % cols) as i32,
                origin_row,
                origin_col,
            );
            // One elevation unit = 1000 m, preserving existing ascent rules and bounded world heights.
            let elevation = Elevation::new(i32::from(cell.mean_m) / 10);
            result.map.insert_geographic(
                MicroHexTile::new(coord, cell.terrain(), elevation, cell.cover[5] < 128),
                cell.macro_id,
                longitude,
                latitude,
                radius,
            )?;
            result.macros.entry(cell.macro_id).or_default().push(coord);
            result.cells.insert(coord, cell);
        }
        if result.macros.len() != polygons.len() {
            return fail("unused macro geometry");
        }
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn asset() -> ImportedMap {
        ImportedMap::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy"),
        )
        .unwrap()
    }
    #[test]
    fn actual_asset_counts_membership_and_reciprocal_adjacency() {
        let data = asset();
        assert_eq!(data.map.len(), 2230);
        assert_eq!(data.macros.len(), 16);
        assert_eq!(data.macros.values().map(Vec::len).min(), Some(23));
        assert_eq!(data.macros.values().map(Vec::len).max(), Some(217));
        assert_eq!(
            data.macro_details.values().filter(|m| m.complete).count(),
            4
        );
        for (&coord, cell) in &data.cells {
            let row = (cell.global_id / 4952) as i32;
            let col = (cell.global_id % 4952) as i32;
            let offsets = if row % 2 == 0 {
                [(0, -1), (0, 1), (-1, -1), (-1, 0), (1, -1), (1, 0)]
            } else {
                [(0, -1), (0, 1), (-1, 0), (-1, 1), (1, 0), (1, 1)]
            };
            for (dr, dc) in offsets {
                let other = local_coordinate(row + dr, col + dc, data.origin_row, data.origin_col);
                assert_eq!(coord.distance_to(other), 1);
                assert_eq!(other.distance_to(coord), 1);
            }
        }
    }
    #[test]
    fn corrupt_and_missing_assets_fail() {
        assert!(ImportedMap::load(Path::new("missing-italy-assets")).is_err());
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy");
        let b = std::fs::read(root.join("northern_italy.echmap")).unwrap();
        let m: Value = serde_json::from_slice(
            &std::fs::read(root.join("northern_italy_metadata.json")).unwrap(),
        )
        .unwrap();
        let g: Value = serde_json::from_slice(
            &std::fs::read(root.join("northern_italy_macrohexes.geojson")).unwrap(),
        )
        .unwrap();
        for length in [0, 8, 115, b.len() - 1] {
            assert!(ImportedMap::decode(&b[..length], m.clone(), &g).is_err());
        }
        for offset in [
            0, 8, 12, 16, 28, 32, 44, 48, 136, 200, 264, 268, 280, 290, 428,
        ] {
            let mut bad = b.clone();
            bad[offset] ^= 255;
            assert!(
                ImportedMap::decode(&bad, m.clone(), &g).is_err(),
                "offset {offset}"
            );
        }
        let mut bad = b.clone();
        bad[432..600].copy_from_slice(&b[264..432]);
        assert!(ImportedMap::decode(&bad, m.clone(), &g).is_err());
    }
    #[test]
    fn v2_preserves_hybrid_measurements_and_uses_source_water_surface() {
        let data = asset();
        let mut counts = [0usize; 20];
        for (coord, cell) in &data.cells {
            let raw = cell.hybrid.as_ref().unwrap();
            counts[usize::from(raw.terrain_id)] += 1;
            assert_eq!(cell.mean_elevation_m(), raw.elev_mean_m);
            assert_eq!(cell.cover, raw.cover_q);
            assert_eq!(cell.macro_id, raw.macro_index);
            let tile = data.map.get(*coord).unwrap();
            assert_eq!(tile.is_traversable(), raw.special_surface_id != 1);
            assert_eq!(
                cell.terrain_label(),
                v2::TERRAIN_LABELS[usize::from(raw.terrain_id)]
            );
            let terrain = match raw.landform_id {
                0 => TerrainClass::Plains,
                1 => TerrainClass::Hills,
                _ => TerrainClass::Mountains,
            };
            // This supplied asset has no cell whose landform was chosen by altitude alone.
            assert_eq!(cell.terrain(), terrain);
        }
        assert_eq!(counts[5], 891); // Forested Mountains retain both components.
        assert_eq!(counts[18], 89);
        assert_eq!(counts[19], 22);
        let mut cell = data.cells.values().next().unwrap().clone();
        let raw = cell.hybrid.as_mut().unwrap();
        raw.elev_mean_m = 3500.0;
        raw.relief_m = 10.0;
        assert_eq!(cell.terrain(), TerrainClass::Plains);
    }

    #[test]
    fn v2_rejects_broken_memberships_components_floats_and_geometry() {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy");
        let b = std::fs::read(root.join("northern_italy.echmap")).unwrap();
        let m: Value = serde_json::from_slice(
            &std::fs::read(root.join("northern_italy_metadata.json")).unwrap(),
        )
        .unwrap();
        let g: Value = serde_json::from_slice(
            &std::fs::read(root.join("northern_italy_macrohexes.geojson")).unwrap(),
        )
        .unwrap();
        let parent = 264 + 2230 * 168;
        let membership = parent + 16 * 32;
        for (offset, value) in [
            (264 + 159, 3),
            (264 + 160, 4),
            (264 + 161, 3),
            (264 + 162, 3),
            (264 + 163, 19),
            (264 + 164, 2),
            (parent + 20, 1),
            (parent + 28, 1),
            (parent + 29, 1),
        ] {
            let mut bad = b.clone();
            bad[offset] = value;
            assert!(
                ImportedMap::decode(&bad, m.clone(), &g).is_err(),
                "offset {offset}"
            );
        }
        let mut bad = b.clone();
        bad[264 + 148] = 1;
        bad[264 + 151] -= 1;
        assert!(ImportedMap::decode(&bad, m.clone(), &g).is_err());
        let mut bad = b.clone();
        bad[264 + 52..264 + 60].copy_from_slice(&f64::NAN.to_le_bytes());
        assert!(ImportedMap::decode(&bad, m.clone(), &g).is_err());
        let mut bad = b.clone();
        bad[membership + 4..membership + 8].copy_from_slice(&b[membership..membership + 4]);
        assert!(ImportedMap::decode(&bad, m.clone(), &g).is_err());
        let mut bad = b.clone();
        bad.push(0);
        assert!(ImportedMap::decode(&bad, m.clone(), &g).is_err());
        let mut bad_m = m.clone();
        bad_m["active_micro_count"] = serde_json::json!(2231);
        assert!(ImportedMap::decode(&b, bad_m, &g).is_err());
        let mut bad_g = g.clone();
        bad_g["features"][0]["properties"]["members"][0] = serde_json::json!(42);
        assert!(ImportedMap::decode(&b, m.clone(), &bad_g).is_err());
        let mut bad_g = g.clone();
        bad_g["features"][0]["geometry"]["coordinates"][0][1][0] = serde_json::json!(0.0);
        assert!(ImportedMap::decode(&b, m, &bad_g).is_err());
    }

    #[test]
    fn v2_sidecars_cannot_override_membership_catalogue_or_rules() {
        let data = asset();
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy");
        let read = |name: &str| -> Value {
            serde_json::from_slice(&std::fs::read(root.join(name)).unwrap()).unwrap()
        };
        let m = read("macro_membership.json");
        let c = read("terrain_catalogue.json");
        let r = read("terrain_rules_used.json");
        assert!(v2::validate_sidecars(&data, &m, &c, &r).is_ok());
        let mut bad = m.clone();
        bad["macros"][0]["member_global_ids"][0] = serde_json::json!(0);
        assert!(v2::validate_sidecars(&data, &bad, &c, &r).is_err());
        let mut bad = c.clone();
        bad["terrain_ids"]["5"] = serde_json::json!("Mountain");
        assert!(v2::validate_sidecars(&data, &m, &bad, &r).is_err());
        let mut bad = r.clone();
        bad["special"]["water_total"] = serde_json::json!(0.1);
        assert!(v2::validate_sidecars(&data, &m, &c, &bad).is_err());
    }

    #[test]
    fn legacy_v1_decoder_still_loads_a_sparse_fixture() {
        let mut m = asset().metadata["grid"]["original_metadata"].clone();
        m["region"]["active_micro_hexes"] = serde_json::json!(1);
        m["region"]["parent_macro_hexes"] = serde_json::json!(1);
        let mut b = b"ECHMAP01".to_vec();
        for n in [1u32, 116, 32, 4952, 2814, 1, 4, 1238, 704] {
            b.extend_from_slice(&n.to_le_bytes());
        }
        for (group, key) in [
            ("region", "centre_latitude_deg"),
            ("region", "centre_longitude_deg"),
            ("region", "width_m"),
            ("region", "height_m"),
            ("global_grid", "projected_micro_side_m"),
            ("global_grid", "true_scale_latitude_deg"),
            ("global_grid", "minimum_latitude_deg"),
            ("global_grid", "maximum_latitude_deg"),
            ("global_grid", "earth_radius_m"),
        ] {
            b.extend_from_slice(&m[group][key].as_f64().unwrap().to_le_bytes());
        }
        let id = 1939u32 * 4952 + 2604;
        let parent = 485u32 * 1238 + 651;
        b.extend_from_slice(&id.to_le_bytes());
        b.extend_from_slice(&parent.to_le_bytes());
        for value in [100i16, 90, 110, 20] {
            b.extend_from_slice(&value.to_le_bytes());
        }
        b.extend_from_slice(&[0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let side = m["global_grid"]["projected_micro_side_m"].as_f64().unwrap();
        let radius = m["global_grid"]["earth_radius_m"].as_f64().unwrap();
        let scale = radius * 50f64.to_radians().cos();
        let xmin = -std::f64::consts::PI * scale;
        let ymin = scale
            * (std::f64::consts::FRAC_PI_4 + (-58f64).to_radians() / 2.0)
                .tan()
                .ln();
        let cx = xmin + (651.0 + 0.5) * 3f64.sqrt() * side * 4.0;
        let cy = ymin + 485.0 * 1.5 * side * 4.0;
        let mut ring = Vec::new();
        for i in 0..6 {
            let angle = (30.0 + 60.0 * f64::from(i)).to_radians();
            let lon = ((cx + side * 4.0 * angle.cos()) / scale).to_degrees();
            let lat = (2.0 * ((cy + side * 4.0 * angle.sin()) / scale).exp().atan()
                - std::f64::consts::FRAC_PI_2)
                .to_degrees();
            ring.push([lon, lat]);
        }
        ring.push(ring[0]);
        let g = serde_json::json!({"features":[{"properties":{"macro_id":parent},"geometry":{"type":"Polygon","coordinates":[ring]}}]});
        let data = ImportedMap::decode(&b, m, &g).unwrap();
        assert_eq!(data.cells.len(), 1);
        assert!(data.cells.values().next().unwrap().hybrid.is_none());
        assert!(data.macro_details.is_empty());
    }

    #[test]
    fn classification_uses_relief_and_all_cover_channels() {
        let mut cell = asset().cells.values().next().unwrap().clone();
        for (i, cover) in LandCover::ALL.into_iter().enumerate() {
            cell.cover = [0; 8];
            cell.cover[i] = 255;
            assert_eq!(cell.land_cover(), cover);
        }
        cell.hybrid = None;
        cell.mean_m = 3500;
        cell.relief_m = 10;
        assert_eq!(cell.terrain(), TerrainClass::Plains);
        cell.relief_m = 300;
        assert_eq!(cell.terrain(), TerrainClass::Hills);
        cell.relief_m = 900;
        assert_eq!(cell.terrain(), TerrainClass::Mountains);
    }
}
