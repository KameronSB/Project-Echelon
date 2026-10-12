//! Validated shared-side rivers on the imported microhex lattice.
//! Candidate queries and presentation consume the same canonical edge records;
//! mechanics opt in separately to resolved records through a versioned policy.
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
    pair_index: BTreeMap<[MicroHexCoord; 2], usize>,
    active_cells: BTreeSet<MicroHexCoord>,
    unresolved_pairs: BTreeSet<[MicroHexCoord; 2]>,
}

/// Absence is known only within a successfully validated candidate selection.
/// Omitted minor reaches remain outside that versioned selection policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RiverPresence {
    Present { class: u8 },
    Absent,
    Unresolved,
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
    /// Validated active coordinate identities, in stable order. Consumers can
    /// require exact immutable-map coverage before indexing resolved sides.
    pub fn validated_active_cells(&self) -> impl Iterator<Item = MicroHexCoord> + '_ {
        self.active_cells.iter().copied()
    }

    /// Symmetric shared-side lookup. Hydrological direction is stored separately
    /// on the edge and never reverses the crossing classification.
    pub fn river_between(&self, a: MicroHexCoord, b: MicroHexCoord) -> RiverPresence {
        if a.distance_to(b) != 1 || self.metadata["complete_for_selection"] != true {
            return RiverPresence::Unresolved;
        }
        let mut pair = [a, b];
        pair.sort_unstable();
        if let Some(&index) = self.pair_index.get(&pair) {
            self.edges
                .get(index)
                .and_then(|edge| edge.source["river_class"].as_u64())
                .filter(|class| (1..=3).contains(class))
                .map_or(RiverPresence::Unresolved, |class| RiverPresence::Present {
                    class: class as u8,
                })
        } else if self.unresolved_pairs.contains(&pair) {
            RiverPresence::Unresolved
        } else if self.active_cells.contains(&a) && self.active_cells.contains(&b) {
            RiverPresence::Absent
        } else {
            RiverPresence::Unresolved
        }
    }

    /// Candidate rivers are mandatory: missing or incomplete topology fails loading.
    pub fn load_candidate(directory: &Path, map: &ImportedMap) -> Result<Self, String> {
        let text = std::fs::read_to_string(directory.join("candidate-rivers.json"))
            .map_err(|e| format!("candidate river data unavailable: {e}"))?;
        let layer = Self::decode(&text, map)?;
        ensure(
            layer.metadata["format"] == "ECHELON_CANDIDATE_RIVERS_1",
            "candidate requires canonical river schema",
        )?;
        Ok(layer)
    }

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
        let candidate = value["format"] == "ECHELON_CANDIDATE_RIVERS_1";
        if candidate {
            ensure(
                value["schema_version"] == 1
                    && value["complete_for_selection"] == true
                    && value["mandatory_po_complete"] == true,
                "candidate river topology is incomplete or unsupported",
            )?;
            let hash = string(&value, "source_sha256")?;
            ensure(
                hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "malformed candidate river source hash",
            )?;
        } else {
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
        let source_key = if candidate { "hyriv_id" } else { "osm_way_id" };
        for source in array(&value, "sources")? {
            ensure(
                source_ids.insert(unsigned(source, source_key)?),
                "duplicate river source ID",
            )?;
            if candidate {
                unsigned(source, "next_down")?;
                unsigned(source, "main_riv")?;
            }
        }
        let mut edges = Vec::new();
        let mut seen = BTreeSet::new();
        let mut used_corners = BTreeSet::new();
        let mut pair_index = BTreeMap::new();
        for edge in array(&value, "edges")? {
            if candidate {
                ensure(
                    (1..=3).contains(&unsigned(edge, "river_class")?)
                        && edge.get("width_m").is_some_and(Value::is_null)
                        && edge["bridge_state"] == "unknown",
                    "candidate river class/unknown measurement mismatch",
                )?;
            } else {
                ensure(
                    edge["movement_ready"] == false
                        && edge["active_in_map"] == true
                        && edge["crossing_status"] == "not_imported",
                    "river edge must remain display-only and touch active crop",
                )?;
            }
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
            let refs = array(
                edge,
                if candidate {
                    "hydroriver_ids"
                } else {
                    "source_way_ids"
                },
            )?;
            ensure(!refs.is_empty(), "river source references missing")?;
            let mut unique_refs = BTreeSet::new();
            for reference in refs {
                ensure(
                    reference
                        .as_u64()
                        .is_some_and(|id| source_ids.contains(&id) && unique_refs.insert(id)),
                    "unknown or duplicate river source",
                )?;
            }
            if !candidate {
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
            }
            let mut key = coords;
            key.sort_unstable();
            ensure(
                pair_index.insert(key, edges.len()).is_none(),
                "duplicate river shared-cell pair",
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
        if candidate {
            validate_candidate_paths(&value, &edges, map)?;
        }
        let mut unresolved_pairs = BTreeSet::new();
        if candidate && let Some(unresolved) = value.get("unresolved_edges") {
            for record in unresolved
                .as_array()
                .ok_or("invalid unresolved river edges")?
            {
                ensure(
                    !string(record, "reason")?.is_empty(),
                    "unresolved river reason missing",
                )?;
                let refs = array(record, "hydroriver_ids")?;
                let mut unique_refs = BTreeSet::new();
                ensure(
                    !refs.is_empty()
                        && refs.iter().all(|id| {
                            id.as_u64()
                                .is_some_and(|n| source_ids.contains(&n) && unique_refs.insert(n))
                        }),
                    "unresolved river source identity missing or duplicated",
                )?;
                ensure(
                    !array(&value, "sources")?.iter().any(|source| {
                        source["name"] == "Po"
                            && source["hyriv_id"]
                                .as_u64()
                                .is_some_and(|id| unique_refs.contains(&id))
                    }),
                    "mandatory Po source cannot have unresolved river edges",
                )?;
                let incidence = array(record, "cells")?;
                ensure(
                    incidence.len() == 2,
                    "unresolved river requires shared-cell pair",
                )?;
                let mut pair = [MicroHexCoord::new(0, 0); 2];
                let mut endpoints = [[(0, 0); 2]; 2];
                let mut active_count = 0;
                for (i, cell) in incidence.iter().enumerate() {
                    let gid = unsigned(cell, "global_hex_id")?;
                    let side_index = unsigned(cell, "side")?;
                    ensure(
                        gid < columns * rows && side_index < 6,
                        "unresolved river incidence outside grid",
                    )?;
                    let row = (gid / columns) as i64;
                    let col = (gid % columns) as i64;
                    endpoints[i] = [
                        OFFSETS[side_index as usize],
                        OFFSETS[(side_index as usize + 1) % 6],
                    ]
                    .map(|(dx, dy)| (2 * col + (row & 1) + dx, 3 * row + dy));
                    endpoints[i].sort_unstable();
                    let is_active = active.contains(&gid);
                    ensure(
                        cell["active"].as_bool() == Some(is_active),
                        "unresolved river crop incidence mismatch",
                    )?;
                    active_count += usize::from(is_active);
                    pair[i] =
                        local_coordinate(row as i32, col as i32, map.origin_row, map.origin_col);
                }
                pair.sort_unstable();
                ensure(
                    active_count > 0
                        && endpoints[0] == endpoints[1]
                        && pair[0].distance_to(pair[1]) == 1
                        && unresolved_pairs.insert(pair),
                    "invalid or duplicated unresolved shared river side",
                )?;
            }
        }
        if let Some(object) = value.as_object_mut() {
            object.remove("edges");
            object.remove("corners");
        }
        Ok(Self {
            edges,
            warning: (!unresolved_pairs.is_empty()).then(||format!(
                "Candidate river coverage is unresolved on {} shared sides; mandatory Po topology is complete",
                unresolved_pairs.len()
            )),
            metadata: value,
            pair_index,
            active_cells: map.cells.keys().copied().collect(),
            unresolved_pairs,
        })
    }
}

fn validate_candidate_paths(
    value: &Value,
    edges: &[ImportedRiverEdge],
    map: &ImportedMap,
) -> Result<(), String> {
    // Exact exposed sides prove a crop entry/exit. A missing interior reach must
    // never be legitimised by splitting a required path into shorter paths.
    let mut boundary_edges = BTreeSet::new();
    for cell in map.cells.values() {
        let cell = cell
            .hybrid
            .as_ref()
            .ok_or("candidate rivers require ECHMAP02 geometry")?;
        let corners = OFFSETS.map(|(dx, dy)| {
            (
                2 * i64::from(cell.col) + i64::from(cell.row & 1) + dx,
                3 * i64::from(cell.row) + dy,
            )
        });
        for i in 0..6 {
            let mut edge = [corners[i], corners[(i + 1) % 6]];
            edge.sort_unstable();
            if !boundary_edges.insert(edge) {
                boundary_edges.remove(&edge);
            }
        }
    }
    let boundary_corners: BTreeSet<_> = boundary_edges
        .into_iter()
        .flatten()
        .map(|(x, y)| format!("v:{x}:{y}"))
        .collect();
    let by_corners: BTreeMap<_, _> = edges
        .iter()
        .map(|edge| {
            let ids = &edge.source["corner_ids"];
            let mut key = [
                ids[0].as_str().unwrap_or_default(),
                ids[1].as_str().unwrap_or_default(),
            ];
            key.sort_unstable();
            (key, edge)
        })
        .collect();
    let po_sources: BTreeSet<_> = array(value, "sources")?
        .iter()
        .filter(|s| {
            s["name"] == "Po"
                && !s["name_evidence"].is_null()
                && s["name_evidence"] != ""
                && s["name_evidence"] != serde_json::json!([])
        })
        .filter_map(|s| s["hyriv_id"].as_u64())
        .collect();
    ensure(
        !po_sources.is_empty(),
        "mandatory Po naming evidence missing",
    )?;
    let paths = array(value, "mandatory_paths")?;
    ensure(!paths.is_empty(), "mandatory Po paths missing")?;
    let mut covered = BTreeSet::new();
    for path in paths {
        ensure(path["name"] == "Po", "unsupported mandatory river path")?;
        let refs: BTreeSet<_> = array(path, "hydroriver_ids")?
            .iter()
            .map(|v| {
                v.as_u64()
                    .filter(|id| po_sources.contains(id))
                    .ok_or("mandatory path has unknown/unreviewed Po source")
            })
            .collect::<Result<_, _>>()?;
        ensure(!refs.is_empty(), "mandatory Po source references missing")?;
        let corners = array(path, "corner_ids")?
            .iter()
            .map(|v| v.as_str().ok_or("invalid mandatory path corner"))
            .collect::<Result<Vec<_>, _>>()?;
        ensure(
            corners.len() >= 2 && corners.iter().collect::<BTreeSet<_>>().len() == corners.len(),
            "mandatory Po path is degenerate or cyclic",
        )?;
        ensure(
            path["start_status"] == "candidate_boundary_entry"
                && path["end_status"] == "candidate_boundary_exit"
                && corners
                    .first()
                    .is_some_and(|c| boundary_corners.contains(*c))
                && corners
                    .last()
                    .is_some_and(|c| boundary_corners.contains(*c)),
            "mandatory Po path endpoints are not proven candidate boundaries",
        )?;
        for segment in corners.windows(2) {
            let mut key = [segment[0], segment[1]];
            key.sort_unstable();
            let edge = by_corners.get(&key).ok_or("incomplete mandatory Po path")?;
            ensure(
                edge.source["flow_from_corner_id"] == segment[0]
                    && edge.source["flow_to_corner_id"] == segment[1],
                "mandatory Po path reverses recorded hydrological flow",
            )?;
            ensure(
                array(&edge.source, "hydroriver_ids")?
                    .iter()
                    .any(|v| v.as_u64().is_some_and(|id| refs.contains(&id))),
                "mandatory Po path crosses unrelated river",
            )?;
            covered.insert(key);
        }
    }
    for (key, edge) in by_corners {
        if array(&edge.source, "hydroriver_ids")?
            .iter()
            .any(|v| v.as_u64().is_some_and(|id| po_sources.contains(&id)))
        {
            ensure(
                covered.contains(&key),
                "Po edge omitted from mandatory topology",
            )?;
        }
    }
    Ok(())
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

    fn candidate_fixture() -> (ImportedMap, Value) {
        let (map, original) = inputs();
        let mut edge = original["edges"][0].clone();
        edge["river_class"] = Value::from(3);
        edge["hydroriver_ids"] = serde_json::json!([17]);
        edge["width_m"] = Value::Null;
        edge["bridge_state"] = Value::from("unknown");
        let corners: Vec<_> = original["corners"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| {
                edge["corner_ids"]
                    .as_array()
                    .unwrap()
                    .contains(&c["corner_id"])
            })
            .cloned()
            .collect();
        let candidate = serde_json::json!({
            "format":"ECHELON_CANDIDATE_RIVERS_1", "schema_version":1,
            "source_sha256":"0000000000000000000000000000000000000000000000000000000000000000",
            "complete_for_selection":true, "mandatory_po_complete":true,
            "active_global_ids": original["active_global_ids"], "grid": original["grid"],
            "corners":corners, "edges":[edge],
            "sources":[{"hyriv_id":17,"next_down":0,"main_riv":17,"name":"Po","name_evidence":"synthetic test evidence"}],
            "mandatory_paths":[{"name":"Po","hydroriver_ids":[17],
                "corner_ids":[edge["flow_from_corner_id"],edge["flow_to_corner_id"]],
                "start_status":"candidate_boundary_entry","end_status":"candidate_boundary_exit"}]
        });
        (map, candidate)
    }

    #[test]
    fn candidate_queries_are_symmetric_and_distinguish_unresolved() {
        let (map, value) = candidate_fixture();
        let rivers = ImportedRivers::decode(&value.to_string(), &map).unwrap();
        let [a, b] = rivers.edges[0].cells;
        assert_eq!(
            rivers.river_between(a, b),
            RiverPresence::Present { class: 3 }
        );
        assert_eq!(rivers.river_between(a, b), rivers.river_between(b, a));
        let (&inside, _) = map
            .cells
            .iter()
            .find(|(c, _)| **c != a && **c != b)
            .unwrap();
        let other = inside
            .checked_neighbours()
            .unwrap()
            .into_iter()
            .find(|c| map.cells.contains_key(c))
            .unwrap();
        assert_eq!(rivers.river_between(inside, other), RiverPresence::Absent);
        assert_eq!(
            rivers.river_between(inside, inside),
            RiverPresence::Unresolved
        );
        assert_eq!(
            ImportedRivers::default().river_between(a, b),
            RiverPresence::Unresolved
        );
        assert_eq!(
            rivers.river_between(
                MicroHexCoord::new(-100, -100),
                MicroHexCoord::new(-99, -100)
            ),
            RiverPresence::Unresolved
        );
    }

    #[test]
    fn failed_selected_reach_queries_remain_unresolved() {
        let (map, mut candidate) = candidate_fixture();
        let (_, legacy) = inputs();
        let edge = legacy["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| {
                e["edge_id"] != candidate["edges"][0]["edge_id"]
                    && e["cells"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .all(|c| c["active"] == true)
            })
            .unwrap();
        candidate["sources"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"hyriv_id":19,"next_down":0,"main_riv":19}));
        candidate["unresolved_edges"] = serde_json::json!([{"cells":edge["cells"],"hydroriver_ids":[19],"reason":"synthetic failed fitting"}]);
        let rivers = ImportedRivers::decode(&candidate.to_string(), &map).unwrap();
        let coords: Vec<_> = edge["cells"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let id = c["global_hex_id"].as_u64().unwrap();
                local_coordinate(
                    (id / 4952) as i32,
                    (id % 4952) as i32,
                    map.origin_row,
                    map.origin_col,
                )
            })
            .collect();
        assert_eq!(
            rivers.river_between(coords[0], coords[1]),
            RiverPresence::Unresolved
        );
        assert_eq!(
            rivers.river_between(coords[1], coords[0]),
            RiverPresence::Unresolved
        );
        candidate["unresolved_edges"][0]["hydroriver_ids"] = serde_json::json!([17]);
        assert!(ImportedRivers::decode(&candidate.to_string(), &map).is_err());
    }

    #[test]
    fn candidate_requires_complete_po_topology_and_exact_geometry() {
        let (map, original) = candidate_fixture();
        for mode in 0..10 {
            let mut value = original.clone();
            match mode {
                0 => value["mandatory_po_complete"] = Value::from(false),
                1 => value["mandatory_paths"][0]["corner_ids"][1] = Value::from("v:0:0"),
                2 => value["edges"][0]["cells"][0]["side"] = Value::from(7),
                3 => value["sources"][0]["name_evidence"] = Value::Null,
                4 => value["edges"][0]["hydroriver_ids"] = serde_json::json!([999]),
                5 => value["active_global_ids"][0] = Value::from(0),
                6 => value["edges"][0]["width_m"] = Value::from(50),
                7 => value["complete_for_selection"] = Value::from(false),
                8 => {
                    let e = value["edges"][0].clone();
                    value["edges"].as_array_mut().unwrap().push(e);
                }
                _ => value["mandatory_paths"][0]["corner_ids"]
                    .as_array_mut()
                    .unwrap()
                    .reverse(),
            }
            assert!(
                ImportedRivers::decode(&value.to_string(), &map).is_err(),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn truncated_po_cannot_claim_interior_vertices_as_crop_boundaries() {
        let (map, mut candidate) = candidate_fixture();
        let (_, original) = inputs();
        let mut edge = original["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|edge| {
                edge["cells"].as_array().unwrap().iter().all(|cell| {
                    let id = cell["global_hex_id"].as_u64().unwrap();
                    let coord = local_coordinate(
                        (id / 4952) as i32,
                        (id % 4952) as i32,
                        map.origin_row,
                        map.origin_col,
                    );
                    map.cells.contains_key(&coord)
                        && coord
                            .checked_neighbours()
                            .unwrap()
                            .iter()
                            .all(|c| map.cells.contains_key(c))
                })
            })
            .unwrap()
            .clone();
        edge["river_class"] = Value::from(3);
        edge["hydroriver_ids"] = serde_json::json!([17]);
        edge["width_m"] = Value::Null;
        edge["bridge_state"] = Value::from("unknown");
        candidate["corners"] = Value::Array(
            original["corners"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|c| {
                    edge["corner_ids"]
                        .as_array()
                        .unwrap()
                        .contains(&c["corner_id"])
                })
                .cloned()
                .collect(),
        );
        candidate["mandatory_paths"][0]["corner_ids"] =
            serde_json::json!([edge["flow_from_corner_id"], edge["flow_to_corner_id"]]);
        candidate["edges"] = serde_json::json!([edge]);
        let error = ImportedRivers::decode(&candidate.to_string(), &map).unwrap_err();
        assert!(
            error.contains("endpoints are not proven candidate boundaries"),
            "{error}"
        );
    }
}
