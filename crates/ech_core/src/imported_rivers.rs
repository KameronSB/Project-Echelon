//! Optional, display-only fitted river edges on the imported microhex lattice.
//! No river fields enter authoritative movement, combat or crossing rules.
use crate::{
    MicroHexCoord,
    imported_map::{ImportedMap, local_coordinate},
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// Exact adjacent hex identities, including the absent neighbour at crop edges.
#[derive(Clone, Debug)]
pub struct ImportedRiverEdge {
    pub cells: [MicroHexCoord; 2],
    /// Original fitted edge attributes. Unknown widths/depths remain JSON null.
    pub source: Value,
}

#[derive(Clone, Debug, Default)]
pub struct ImportedRivers {
    pub edges: Vec<ImportedRiverEdge>,
    /// Failure affects this optional display layer, never terrain loading.
    pub warning: Option<String>,
    /// Source identity, attribution, limitations and referenced source evidence.
    pub metadata: Value,
}

const OFFSETS: [(i64, i64); 6] = [(1, 1), (0, 2), (-1, 1), (-1, -1), (0, -2), (1, -1)];
fn number(value: &Value, name: &str) -> Result<f64, String> {
    value[name]
        .as_f64()
        .filter(|x| x.is_finite())
        .ok_or_else(|| format!("missing/non-finite river {name}"))
}
fn unsigned(value: &Value, name: &str) -> Result<u64, String> {
    value[name]
        .as_u64()
        .ok_or_else(|| format!("invalid river {name}"))
}
fn string<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    value[name]
        .as_str()
        .ok_or_else(|| format!("missing river {name}"))
}
fn array<'a>(value: &'a Value, name: &str) -> Result<&'a Vec<Value>, String> {
    value[name]
        .as_array()
        .ok_or_else(|| format!("missing river {name}"))
}
fn close(a: f64, b: f64) -> Result<(), String> {
    if (a - b).abs() > 0.000_001 {
        Err("river grid/edge geometry disagrees with imported map".into())
    } else {
        Ok(())
    }
}
fn ensure(condition: bool, message: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

impl ImportedRivers {
    pub fn load_optional(directory: &Path, map: &ImportedMap) -> Self {
        let result = std::fs::read_to_string(directory.join("rivers.json"))
            .map_err(|e| format!("cannot read rivers.json: {e}"))
            .and_then(|text| Self::decode(&text, map));
        match result {
            Ok(layer) => layer,
            Err(error) => Self {
                warning: Some(format!("River display unavailable: {error}")),
                ..Self::default()
            },
        }
    }

    /// Validate the packaged original edge records against V2 provenance and
    /// every active cell identity, then prove both sides share the stored corners.
    pub fn decode(text: &str, map: &ImportedMap) -> Result<Self, String> {
        let mut value: Value =
            serde_json::from_str(text).map_err(|e| format!("invalid river JSON: {e}"))?;
        ensure(
            value["format"] == "ECHELON_RIVER_DISPLAY_1"
                && value["source_format"] == "ECHELON_RIVER_EDGES_1",
            "unsupported river format",
        )?;
        ensure(
            value["movement_ready"] == false
                && value["review_required"] == true
                && array(&value, "crossings")?.is_empty(),
            "river layer must remain display-only with unknown crossings",
        )?;
        let source_hash = string(&value, "terrain_map_sha256")?;
        ensure(
            source_hash.len() == 64
                && map.metadata["source_provenance"]["original_map_sha256"].as_str()
                    == Some(source_hash),
            "river source map identity does not match V2 provenance",
        )?;
        for key in [
            "source_layer_sha256",
            "target_map_sha256",
            "active_hex_ids_sha256",
            "grid_hash_sha256",
        ] {
            let hash = string(&value, key)?;
            ensure(
                hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "malformed river provenance hash",
            )?;
        }
        let mut expected_ids: Vec<_> = map.cells.values().map(|c| u64::from(c.global_id)).collect();
        expected_ids.sort_unstable();
        let ids: Vec<_> = array(&value, "active_global_ids")?
            .iter()
            .map(|id| {
                id.as_u64()
                    .ok_or("invalid active river global ID".to_owned())
            })
            .collect::<Result<_, _>>()?;
        ensure(
            ids == expected_ids,
            "river active footprint differs from imported microhex IDs",
        )?;
        let active: BTreeSet<_> = expected_ids.into_iter().collect();
        let grid = &value["grid"];
        let terrain_grid = &map.metadata["grid"];
        ensure(
            grid["schema"] == "echelon-spherical-mercator-odd-r-v1"
                && grid["orientation"] == "pointy"
                && grid["row_direction"] == "north"
                && grid["offset"] == "odd-r",
            "unsupported river grid orientation",
        )?;
        let columns = unsigned(grid, "columns")?;
        let rows = unsigned(grid, "rows")?;
        ensure(
            columns == unsigned(terrain_grid, "columns")?
                && rows == unsigned(terrain_grid, "rows")?
                && columns == 4952
                && rows == 2814,
            "river global dimensions disagree with map",
        )?;
        for (river_key, map_key) in [
            ("side_projected_m", "projected_micro_side_m"),
            ("earth_radius_m", "earth_radius_m"),
            ("true_scale_latitude_deg", "true_scale_latitude_deg"),
            ("minimum_latitude_deg", "minimum_latitude_deg"),
            ("maximum_latitude_deg", "maximum_latitude_deg"),
            ("x_origin_m", "origin_x_m"),
            ("y_origin_m", "origin_y_m"),
        ] {
            close(number(grid, river_key)?, number(terrain_grid, map_key)?)?;
        }
        ensure(
            grid["side_names"] == serde_json::json!(["NE", "NW", "W", "SW", "SE", "E"])
                && grid["corner_offset_units"] == serde_json::json!(OFFSETS),
            "river side/corner convention mismatch",
        )?;
        let side = number(grid, "side_projected_m")?;
        let x_unit = number(grid, "corner_x_unit_m")?;
        let y_unit = number(grid, "corner_y_unit_m")?;
        close(x_unit, side * 3.0_f64.sqrt() / 2.0)?;
        close(y_unit, side / 2.0)?;
        let x_origin = number(grid, "x_origin_m")?;
        let y_origin = number(grid, "y_origin_m")?;
        let scale_radius = number(grid, "earth_radius_m")?
            * number(grid, "true_scale_latitude_deg")?.to_radians().cos();
        let mut corners = BTreeMap::new();
        for corner in array(&value, "corners")? {
            let id = string(corner, "corner_id")?;
            let x = corner["lattice_x"]
                .as_i64()
                .ok_or("invalid river corner lattice X")?;
            let y = corner["lattice_y"]
                .as_i64()
                .ok_or("invalid river corner lattice Y")?;
            ensure(
                (0..=2 * columns as i64 + 2).contains(&x)
                    && (-2..=3 * rows as i64 + 2).contains(&y),
                "river corner outside global lattice bounds",
            )?;
            ensure(
                id == format!("v:{x}:{y}"),
                "river corner ID does not match lattice coordinates",
            )?;
            let projected_x = number(corner, "x_projected_m")?;
            let projected_y = number(corner, "y_projected_m")?;
            close(projected_x, x_origin + x as f64 * x_unit)?;
            close(projected_y, y_origin + y as f64 * y_unit)?;
            close(
                number(corner, "longitude")?,
                (projected_x / scale_radius).to_degrees(),
            )?;
            close(
                number(corner, "latitude")?,
                (2.0 * (projected_y / scale_radius).exp().atan() - std::f64::consts::FRAC_PI_2)
                    .to_degrees(),
            )?;
            ensure(
                corners.insert(id.to_owned(), (x, y)).is_none(),
                "duplicate river corner",
            )?;
        }
        let mut source_ids = BTreeSet::new();
        for source in array(&value, "sources")? {
            ensure(
                source_ids.insert(unsigned(source, "osm_way_id")?),
                "duplicate river source way ID",
            )?;
        }
        let mut edges = Vec::new();
        let mut seen = BTreeSet::new();
        let mut used_corners = BTreeSet::new();
        for edge in array(&value, "edges")? {
            ensure(
                edge["movement_ready"] == false
                    && edge["active_in_map"] == true
                    && edge["crossing_status"] == "not_imported",
                "river edge must remain display-only and touch active crop",
            )?;
            let corner_ids = array(edge, "corner_ids")?;
            ensure(
                corner_ids.len() == 2,
                "river edge must have two corner endpoints",
            )?;
            let mut pair = [(0, 0); 2];
            for (i, id) in corner_ids.iter().enumerate() {
                let id = id.as_str().ok_or("invalid river corner reference")?;
                pair[i] = *corners.get(id).ok_or("missing river corner reference")?;
                used_corners.insert(id.to_owned());
            }
            pair.sort_unstable();
            ensure(
                pair[0] != pair[1] && seen.insert(pair),
                "duplicate or degenerate river edge",
            )?;
            ensure(
                string(edge, "edge_id")?
                    == format!("e:{}:{}:{}:{}", pair[0].0, pair[0].1, pair[1].0, pair[1].1),
                "river edge ID disagrees with corners",
            )?;
            close(
                (((pair[0].0 - pair[1].0) as f64 * x_unit).powi(2)
                    + ((pair[0].1 - pair[1].1) as f64 * y_unit).powi(2))
                .sqrt(),
                side,
            )?;
            let flow_from = string(edge, "flow_from_corner_id")?;
            let flow_to = string(edge, "flow_to_corner_id")?;
            ensure(
                flow_from != flow_to
                    && corner_ids.iter().any(|v| v == flow_from)
                    && corner_ids.iter().any(|v| v == flow_to),
                "invalid river flow references",
            )?;
            let incidences = array(edge, "cells")?;
            ensure(
                incidences.len() == 2,
                "active river edge requires both shared-cell identities",
            )?;
            let mut coords = [MicroHexCoord::new(0, 0); 2];
            let mut sides = [0; 2];
            let mut active_count = 0;
            for (i, cell) in incidences.iter().enumerate() {
                let gid = unsigned(cell, "global_hex_id")?;
                let side_index = unsigned(cell, "side")?;
                ensure(
                    gid < columns * rows && side_index < 6,
                    "river cell/side outside grid",
                )?;
                let row = (gid / columns) as i64;
                let col = (gid % columns) as i64;
                sides[i] = side_index;
                let endpoints = [
                    OFFSETS[side_index as usize],
                    OFFSETS[(side_index as usize + 1) % 6],
                ];
                let mut expected =
                    endpoints.map(|(dx, dy)| (2 * col + (row & 1) + dx, 3 * row + dy));
                expected.sort_unstable();
                ensure(
                    expected == pair,
                    "river endpoints do not coincide with shared hex side",
                )?;
                let is_active = active.contains(&gid);
                ensure(
                    cell["active"].as_bool() == Some(is_active),
                    "river crop incidence disagrees with imported map",
                )?;
                active_count += usize::from(is_active);
                coords[i] =
                    local_coordinate(row as i32, col as i32, map.origin_row, map.origin_col);
            }
            ensure(
                active_count > 0
                    && (sides[0] + 3) % 6 == sides[1]
                    && coords[0].distance_to(coords[1]) == 1,
                "river sides are not reciprocal neighbours",
            )?;
            let refs = array(edge, "source_way_ids")?;
            ensure(!refs.is_empty(), "river source references missing")?;
            for reference in refs {
                ensure(
                    reference
                        .as_u64()
                        .is_some_and(|id| source_ids.contains(&id)),
                    "unknown river source way",
                )?;
            }
            let widths = ["reported_width_min_m", "reported_width_max_m"]
                .map(|key| edge.get(key).ok_or_else(|| format!("missing river {key}")));
            let low = widths[0].as_ref().map_err(Clone::clone)?;
            let high = widths[1].as_ref().map_err(Clone::clone)?;
            ensure(
                (low.is_null() && high.is_null())
                    || (low.as_f64().is_some_and(|v| v.is_finite() && v > 0.0)
                        && high.as_f64().is_some_and(|v| {
                            v.is_finite() && v >= low.as_f64().unwrap_or(f64::INFINITY)
                        })),
                "invalid reported river width range",
            )?;
            ensure(
                matches!(
                    string(edge, "geometry_status")?,
                    "needs_review" | "candidate"
                ) && array(edge, "review_reasons")?.iter().all(Value::is_string),
                "missing river geometry review attributes",
            )?;
            edges.push(ImportedRiverEdge {
                cells: coords,
                source: edge.clone(),
            });
        }
        ensure(
            !edges.is_empty() && used_corners.len() == corners.len(),
            "empty river layer or unreferenced corners",
        )?;
        if let Some(object) = value.as_object_mut() {
            object.remove("edges");
            object.remove("corners");
        }
        Ok(Self {
            edges,
            warning: None,
            metadata: value,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn inputs() -> (ImportedMap, Value) {
        let directory =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy");
        let map = ImportedMap::load(&directory).unwrap();
        let value =
            serde_json::from_str(&std::fs::read_to_string(directory.join("rivers.json")).unwrap())
                .unwrap();
        (map, value)
    }
    #[test]
    fn fitted_edges_are_shared_sides_including_partial_crop() {
        let (map, value) = inputs();
        let rivers = ImportedRivers::decode(&value.to_string(), &map).unwrap();
        assert_eq!(rivers.edges.len(), 1042);
        assert_eq!(
            rivers
                .edges
                .iter()
                .filter(|e| e.cells.iter().filter(|c| map.cells.contains_key(c)).count() == 1)
                .count(),
            50
        );
        assert!(
            rivers
                .edges
                .iter()
                .all(|e| e.cells[0].distance_to(e.cells[1]) == 1
                    && e.source["movement_ready"] == false
                    && e.source["crossing_status"] == "not_imported")
        );
        assert_eq!(
            rivers
                .edges
                .iter()
                .filter(|e| e.source["reported_width_min_m"].is_null())
                .count(),
            1013
        );
        assert!(rivers.warning.is_none());
    }
    #[test]
    fn identity_side_alignment_duplicate_and_readiness_fail_closed() {
        let (map, original) = inputs();
        for mode in 0..7 {
            let mut bad = original.clone();
            match mode {
                0 => bad["terrain_map_sha256"] = Value::String("0".repeat(64)),
                1 => bad["active_global_ids"][0] = Value::from(0),
                2 => bad["corners"][0]["x_projected_m"] = Value::from(0),
                3 => bad["edges"][0]["cells"][0]["side"] = Value::from(8),
                4 => {
                    let edge = bad["edges"][0].clone();
                    bad["edges"].as_array_mut().unwrap().push(edge);
                }
                5 => bad["edges"][0]["movement_ready"] = Value::from(true),
                _ => bad["edges"][0]["cells"][0]["active"] = Value::from(false),
            }
            assert!(
                ImportedRivers::decode(&bad.to_string(), &map).is_err(),
                "mode {mode}"
            );
        }
        assert!(ImportedRivers::decode("{", &map).is_err());
    }
    #[test]
    fn missing_rivers_are_nonblocking_with_clear_warning() {
        let (map, _) = inputs();
        let rivers = ImportedRivers::load_optional(Path::new("missing-optional-river-layer"), &map);
        assert!(rivers.edges.is_empty());
        assert!(
            rivers
                .warning
                .unwrap()
                .contains("River display unavailable")
        );
        assert_eq!(map.cells.len(), 2230);
    }
}
