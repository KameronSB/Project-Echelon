//! ECHMAP02 decoder adapted from the supplied `echmap_v2_reader.rs` and actual
//! `map_v2/binary.py` writer. Keeps source hybrid attributes and explicit hierarchy.
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Error, ErrorKind};

pub const GRID_ID: &str = "echelon-spherical-mercator-odd-r-v1";
pub const HIERARCHY_ID: &str = "axial-r8-a9_8-b-8_17-v1";
pub const HEADER_SIZE: usize = 264;
pub const CELL_SIZE: usize = 168;
pub const MACRO_SIZE: usize = 32;

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub columns: u32,
    pub rows: u32,
    pub earth_radius_m: f64,
    pub true_scale_latitude_deg: f64,
    pub minimum_latitude_deg: f64,
    pub maximum_latitude_deg: f64,
    pub projected_micro_side_m: f64,
    pub origin_x_m: f64,
    pub origin_y_m: f64,
    pub centre_latitude_deg: f64,
    pub centre_longitude_deg: f64,
    pub width_m: f64,
    pub height_m: f64,
}
impl Header {
    fn floats(&self) -> [f64; 11] {
        [
            self.earth_radius_m,
            self.true_scale_latitude_deg,
            self.minimum_latitude_deg,
            self.maximum_latitude_deg,
            self.projected_micro_side_m,
            self.origin_x_m,
            self.origin_y_m,
            self.centre_latitude_deg,
            self.centre_longitude_deg,
            self.width_m,
            self.height_m,
        ]
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub global_id: u32,
    pub local_index: u32,
    pub row: u32,
    pub col: u32,
    pub macro_index: u32,
    pub center_x_m: f64,
    pub center_y_m: f64,
    pub longitude: f64,
    pub latitude: f64,
    pub elev_mean_m: f64,
    pub elev_min_m: f64,
    pub elev_max_m: f64,
    pub relief_m: f64,
    /// built, cropland, forest, grass/shrub, wetland, water, bare, snow.
    pub cover_fractions: [f64; 8],
    pub cover_q: [u8; 8],
    pub road_class: u8,
    pub rail_class: u8,
    pub river_class: u8,
    pub landform_id: u8,
    pub natural_cover_id: u8,
    pub urban_id: u8,
    pub special_surface_id: u8,
    pub terrain_id: u8,
    pub settlement_boundary_uncertain: bool,
}
impl Cell {
    fn floats(&self) -> [f64; 16] {
        let mut values = [0.; 16];
        values[..8].copy_from_slice(&[
            self.center_x_m,
            self.center_y_m,
            self.longitude,
            self.latitude,
            self.elev_mean_m,
            self.elev_min_m,
            self.elev_max_m,
            self.relief_m,
        ]);
        values[8..].copy_from_slice(&self.cover_fractions);
        values
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Macro {
    pub macro_index: u32,
    pub lattice_a: i32,
    pub lattice_b: i32,
    pub center_q: i32,
    pub center_r: i32,
    pub complete: bool,
    /// Regional local cell indices; these are not global IDs.
    pub members: Vec<u32>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Map {
    pub header: Header,
    pub cells: Vec<Cell>,
    pub macros: Vec<Macro>,
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}
struct Cursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}
impl<'a> Cursor<'a> {
    fn take<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        let end = self
            .pos
            .checked_add(N)
            .ok_or_else(|| invalid("offset overflow"))?;
        let source = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| invalid("truncated ECHMAP02"))?;
        let mut value = [0; N];
        value.copy_from_slice(source);
        self.pos = end;
        Ok(value)
    }
    fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take::<1>()?[0])
    }
    fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    fn i32(&mut self) -> io::Result<i32> {
        Ok(i32::from_le_bytes(self.take()?))
    }
    fn f64(&mut self) -> io::Result<f64> {
        Ok(f64::from_le_bytes(self.take()?))
    }
    fn identifier(&mut self, expected: &str) -> io::Result<()> {
        let actual = self.take::<64>()?;
        let mut canonical = [0u8; 64];
        canonical[..expected.len()].copy_from_slice(expected.as_bytes());
        if actual != canonical {
            return Err(invalid("unsupported grid/hierarchy identifier"));
        }
        Ok(())
    }
}

pub fn validate(map: &Map) -> io::Result<()> {
    let h = &map.header;
    let global_count = u64::from(h.columns) * u64::from(h.rows);
    if h.columns == 0 || h.rows == 0 || global_count > 0x1_0000_0000 {
        return Err(invalid("invalid grid dimensions"));
    }
    if h.floats().iter().any(|x| !x.is_finite())
        || h.earth_radius_m <= 0.
        || h.projected_micro_side_m <= 0.
        || h.width_m <= 0.
        || h.height_m <= 0.
        || !(-90. < h.minimum_latitude_deg
            && h.minimum_latitude_deg < h.maximum_latitude_deg
            && h.maximum_latitude_deg < 90.)
    {
        return Err(invalid("invalid grid parameters"));
    }
    if (h.columns, h.rows) != (4952, 2814)
        || h.earth_radius_m != 6371008.8
        || h.true_scale_latitude_deg != 50.
        || h.minimum_latitude_deg != -58.
        || h.maximum_latitude_deg != 72.
    {
        return Err(invalid(
            "grid parameters disagree with fixed grid identifier",
        ));
    }
    let pi = std::f64::consts::PI;
    let scale_radius = 6371008.8 * 50_f64.to_radians().cos();
    let expected_side = 2. * pi * scale_radius / (4952. * 3_f64.sqrt());
    let expected_origin_y = scale_radius * (pi / 4. + (-58_f64).to_radians() / 2.).tan().ln();
    if (h.projected_micro_side_m - expected_side).abs() > 1e-9
        || (h.origin_x_m + pi * scale_radius).abs() > 1e-7
        || (h.origin_y_m - expected_origin_y).abs() > 1e-7
    {
        return Err(invalid(
            "grid side/origins disagree with fixed grid identifier",
        ));
    }
    if map.cells.is_empty()
        || map.macros.is_empty()
        || map.cells.len() > u32::MAX as usize
        || map.macros.len() > u32::MAX as usize
    {
        return Err(invalid("empty or oversized tables"));
    }
    let mut previous = None;
    for (index, cell) in map.cells.iter().enumerate() {
        if previous.is_some_and(|p| cell.global_id <= p)
            || u64::from(cell.global_id) >= global_count
            || cell.local_index as usize != index
            || cell.row != cell.global_id / h.columns
            || cell.col != cell.global_id % h.columns
            || cell.macro_index as usize >= map.macros.len()
        {
            return Err(invalid(
                "invalid/sorted global ID, local index, row/col or parent",
            ));
        }
        previous = Some(cell.global_id);
        if cell.floats().iter().any(|x| !x.is_finite())
            || cell.elev_min_m > cell.elev_mean_m
            || cell.elev_mean_m > cell.elev_max_m
            || cell.relief_m < 0.
            || (cell.relief_m - (cell.elev_max_m - cell.elev_min_m)).abs() > 1e-7
        {
            return Err(invalid("invalid elevation or non-finite measurements"));
        }
        let expected_x = h.origin_x_m
            + 3_f64.sqrt()
                * h.projected_micro_side_m
                * (f64::from(cell.col) + 0.5 * f64::from(cell.row & 1));
        let expected_y = h.origin_y_m + 1.5 * h.projected_micro_side_m * f64::from(cell.row);
        let expected_lon = (expected_x / scale_radius).to_degrees();
        let expected_lat = (2. * (expected_y / scale_radius).exp().atan() - pi / 2.).to_degrees();
        if (cell.center_x_m - expected_x).abs() > 1e-6
            || (cell.center_y_m - expected_y).abs() > 1e-6
            || (cell.longitude - expected_lon).abs() > 1e-9
            || (cell.latitude - expected_lat).abs() > 1e-9
        {
            return Err(invalid(
                "cell coordinates disagree with exact grid row/column",
            ));
        }
        if cell.cover_fractions.iter().any(|x| *x < 0. || *x > 1.)
            || (cell.cover_fractions.iter().sum::<f64>() - 1.).abs() > 1e-8
            || cell.cover_q.iter().map(|x| u32::from(*x)).sum::<u32>() != 255
        {
            return Err(invalid("invalid cover fractions or quantized sum"));
        }
        if cell.road_class > 4
            || cell.rail_class > 2
            || cell.river_class > 3
            || cell.landform_id > 2
            || cell.natural_cover_id > 3
            || cell.urban_id > 2
            || cell.special_surface_id > 2
            || cell.terrain_id > 19
        {
            return Err(invalid("invalid infrastructure or terrain enum"));
        }
        let expected_terrain = if cell.special_surface_id > 0 {
            17 + cell.special_surface_id
        } else {
            3 * (if cell.urban_id > 0 {
                3 + cell.urban_id
            } else {
                cell.natural_cover_id
            }) + cell.landform_id
        };
        if cell.terrain_id != expected_terrain {
            return Err(invalid("terrain ID disagrees with components"));
        }
    }
    let mut seen = vec![false; map.cells.len()];
    let mut lattice = BTreeSet::new();
    for (index, parent) in map.macros.iter().enumerate() {
        let a = i64::from(parent.lattice_a);
        let b = i64::from(parent.lattice_b);
        if parent.macro_index as usize != index
            || (i64::from(parent.center_q), i64::from(parent.center_r))
                != (9 * a - 8 * b, 8 * a + 17 * b)
            || !lattice.insert((a, b))
            || parent.members.is_empty()
            || parent.members.len() > 217
            || parent.complete != (parent.members.len() == 217)
        {
            return Err(invalid(
                "invalid macro lattice, index, count or completeness",
            ));
        }
        let mut previous_member = None;
        for &member in &parent.members {
            // The only regional Vec indexing uses a validated local index.
            let local = member as usize;
            if local >= map.cells.len()
                || previous_member.is_some_and(|p| member <= p)
                || seen[local]
            {
                return Err(invalid(
                    "macro member out of bounds, unsorted or assigned twice",
                ));
            }
            previous_member = Some(member);
            seen[local] = true;
            let cell = &map.cells[local];
            let q = i64::from(cell.col) - (i64::from(cell.row) - i64::from(cell.row & 1)) / 2;
            let dq = q - i64::from(parent.center_q);
            let dr = i64::from(cell.row) - i64::from(parent.center_r);
            if cell.macro_index as usize != index || dq.abs().max(dr.abs()).max((dq + dr).abs()) > 8
            {
                return Err(invalid(
                    "macro member has incorrect parent or exceeds radius 8",
                ));
            }
        }
    }
    if seen.iter().any(|v| !v) {
        return Err(invalid("cell missing explicit parent"));
    }
    Ok(())
}

pub fn decode(bytes: &[u8]) -> io::Result<Map> {
    let mut c = Cursor { bytes, pos: 0 };
    if &c.take::<8>()? != b"ECHMAP02"
        || c.u32()? != 2
        || c.u32()? as usize != HEADER_SIZE
        || c.u32()? as usize != CELL_SIZE
        || c.u32()? as usize != MACRO_SIZE
    {
        return Err(invalid("unsupported ECHMAP format/version/record sizes"));
    }
    let columns = c.u32()?;
    let rows = c.u32()?;
    let nc = c.u32()? as usize;
    let nm = c.u32()? as usize;
    let ni = c.u32()? as usize;
    if c.u32()? != 0 || ni != nc {
        return Err(invalid("unsupported readiness flags or member count"));
    }
    let expected = nc
        .checked_mul(CELL_SIZE)
        .and_then(|n| n.checked_add(HEADER_SIZE))
        .and_then(|n| nm.checked_mul(MACRO_SIZE).and_then(|m| n.checked_add(m)))
        .and_then(|n| ni.checked_mul(4).and_then(|m| n.checked_add(m)))
        .ok_or_else(|| invalid("file size overflow"))?;
    if bytes.len() != expected {
        return Err(invalid("file length disagrees with tables"));
    }
    let header = Header {
        columns,
        rows,
        earth_radius_m: c.f64()?,
        true_scale_latitude_deg: c.f64()?,
        minimum_latitude_deg: c.f64()?,
        maximum_latitude_deg: c.f64()?,
        projected_micro_side_m: c.f64()?,
        origin_x_m: c.f64()?,
        origin_y_m: c.f64()?,
        centre_latitude_deg: c.f64()?,
        centre_longitude_deg: c.f64()?,
        width_m: c.f64()?,
        height_m: c.f64()?,
    };
    c.identifier(GRID_ID)?;
    c.identifier(HIERARCHY_ID)?;
    let mut cells = Vec::with_capacity(nc);
    for _ in 0..nc {
        let global_id = c.u32()?;
        let local_index = c.u32()?;
        let row = c.u32()?;
        let col = c.u32()?;
        let macro_index = c.u32()?;
        let center_x_m = c.f64()?;
        let center_y_m = c.f64()?;
        let longitude = c.f64()?;
        let latitude = c.f64()?;
        let elev_mean_m = c.f64()?;
        let elev_min_m = c.f64()?;
        let elev_max_m = c.f64()?;
        let relief_m = c.f64()?;
        let mut cover_fractions = [0.; 8];
        for value in &mut cover_fractions {
            *value = c.f64()?;
        }
        let cover_q = c.take::<8>()?;
        let road_class = c.u8()?;
        let rail_class = c.u8()?;
        let river_class = c.u8()?;
        let landform_id = c.u8()?;
        let natural_cover_id = c.u8()?;
        let urban_id = c.u8()?;
        let special_surface_id = c.u8()?;
        let terrain_id = c.u8()?;
        let uncertainty = c.u32()?;
        if uncertainty > 1 {
            return Err(invalid("unknown uncertainty flags"));
        }
        cells.push(Cell {
            global_id,
            local_index,
            row,
            col,
            macro_index,
            center_x_m,
            center_y_m,
            longitude,
            latitude,
            elev_mean_m,
            elev_min_m,
            elev_max_m,
            relief_m,
            cover_fractions,
            cover_q,
            road_class,
            rail_class,
            river_class,
            landform_id,
            natural_cover_id,
            urban_id,
            special_surface_id,
            terrain_id,
            settlement_boundary_uncertain: uncertainty == 1,
        });
    }
    let mut macros = Vec::with_capacity(nm);
    let mut ranges = Vec::with_capacity(nm);
    let mut offset = 0usize;
    for _ in 0..nm {
        let macro_index = c.u32()?;
        let lattice_a = c.i32()?;
        let lattice_b = c.i32()?;
        let center_q = c.i32()?;
        let center_r = c.i32()?;
        let start = c.u32()? as usize;
        let count = c.u32()? as usize;
        let complete = c.u8()?;
        if start != offset
            || count > ni.saturating_sub(offset)
            || complete > 1
            || c.take::<3>()? != [0, 0, 0]
        {
            return Err(invalid("invalid macro range/complete/reserved bytes"));
        }
        offset += count;
        ranges.push(count);
        macros.push(Macro {
            macro_index,
            lattice_a,
            lattice_b,
            center_q,
            center_r,
            complete: complete == 1,
            members: Vec::new(),
        });
    }
    if offset != ni {
        return Err(invalid("unreferenced membership entries"));
    }
    for (parent, count) in macros.iter_mut().zip(ranges) {
        for _ in 0..count {
            parent.members.push(c.u32()?);
        }
    }
    let map = Map {
        header,
        cells,
        macros,
    };
    validate(&map)?;
    Ok(map)
}

pub const TERRAIN_LABELS: [&str; 20] = [
    "Plains",
    "Open Hills",
    "Open Mountains",
    "Forested Plains",
    "Forested Hills",
    "Forested Mountains",
    "Marshland",
    "Wetland Hills",
    "Mountain Wetlands",
    "Barren Plains",
    "Rocky Hills",
    "Rocky Mountains",
    "Town Urban",
    "Hillside Town Urban",
    "Mountain Town Urban",
    "City Urban",
    "Hillside City Urban",
    "Mountain City Urban",
    "Water",
    "Permanent Snow/Ice",
];

use super::{ImportedCell, ImportedMap, local_coordinate, number};
use crate::candidate_urban::UrbanPolicy;
use crate::{Elevation, MicroHexMap, MicroHexTile};
use serde_json::Value;

pub(super) fn import(
    bytes: &[u8],
    metadata: Value,
    geometry: &Value,
) -> Result<ImportedMap, String> {
    let raw = decode(bytes).map_err(|e| format!("Northern Italy ECHMAP02: {e}"))?;
    validate_metadata(&raw, &metadata)?;
    validate_geometry(&raw, geometry)?;
    validate_classification(
        &raw.cells.iter().collect::<Vec<_>>(),
        ClassificationPolicy::from_metadata(&metadata)?,
    )?;
    // Same Po valley origin as V1: the source micro lattice/active footprint is unchanged.
    let origin_row = 1939;
    let origin_col = 2604;
    let mut result = ImportedMap {
        map: MicroHexMap::new(),
        cells: BTreeMap::new(),
        macros: BTreeMap::new(),
        macro_details: raw.macros.into_iter().map(|m| (m.macro_index, m)).collect(),
        metadata,
        origin_row,
        origin_col,
        rivers: crate::imported_rivers::ImportedRivers::default(),
        candidate_data: None,
    };
    for source in raw.cells {
        // Legacy summaries are rounded presentation conveniences only. All exact measurements
        // remain available in hybrid; elevation and gameplay use those original values.
        if source.elev_min_m < f64::from(i16::MIN)
            || source.elev_max_m > f64::from(i16::MAX)
            || source.relief_m > f64::from(u16::MAX)
        {
            return Err("ECHMAP02 elevation exceeds supported physical bounds".into());
        }
        let coord = local_coordinate(source.row as i32, source.col as i32, origin_row, origin_col);
        let elevation = Elevation::new((source.elev_mean_m / 10.0) as i32);
        let traversable = source.special_surface_id != 1;
        let (longitude, latitude) = (source.longitude, source.latitude);
        let cell = ImportedCell {
            global_id: source.global_id,
            macro_id: source.macro_index,
            mean_m: source.elev_mean_m.round() as i16,
            min_m: source.elev_min_m.round() as i16,
            max_m: source.elev_max_m.round() as i16,
            relief_m: source.relief_m.round() as u16,
            cover: source.cover_q,
            road: source.road_class,
            rail: source.rail_class,
            river: source.river_class,
            flags: 0,
            hybrid: Some(source),
        };
        result.map.insert_geographic(
            MicroHexTile::new(coord, cell.terrain(), elevation, traversable),
            cell.macro_id,
            longitude,
            latitude,
            raw.header.earth_radius_m,
        )?;
        result.macros.entry(cell.macro_id).or_default().push(coord);
        result.cells.insert(coord, cell);
    }
    Ok(result)
}

fn validate_metadata(raw: &Map, metadata: &Value) -> Result<(), String> {
    let grid = &metadata["grid"];
    if metadata["format"] != "ECHMAP02"
        || number(metadata, "version")? != 2
        || number(metadata, "active_micro_count")? as usize != raw.cells.len()
        || number(metadata, "macro_count")? as usize != raw.macros.len()
        || number(grid, "columns")? != raw.header.columns
        || number(grid, "rows")? != raw.header.rows
        || grid["grid_id"] != GRID_ID
        || grid["hierarchy_id"] != HIERARCHY_ID
        || grid["coordinate_convention"] != "pointy-top odd-r"
        || grid["macro_axial_origin"] != serde_json::json!([0, 0])
        || grid["macro_basis_A"] != serde_json::json!([9, 8])
        || grid["macro_basis_B"] != serde_json::json!([-8, 17])
        || number(grid, "macro_radius")? != 8
    {
        return Err("ECHMAP02 metadata/header/hierarchy mismatch".into());
    }
    for field in [
        "global_seam_ready",
        "connected_networks_ready",
        "river_movement_ready",
    ] {
        if metadata[field] != false {
            return Err(format!("ECHMAP02 unsupported {field}"));
        }
    }
    let keys = [
        "earth_radius_m",
        "true_scale_latitude_deg",
        "minimum_latitude_deg",
        "maximum_latitude_deg",
        "projected_micro_side_m",
        "origin_x_m",
        "origin_y_m",
        "centre_latitude_deg",
        "centre_longitude_deg",
        "width_m",
        "height_m",
    ];
    for (key, value) in keys.into_iter().zip(raw.header.floats()) {
        if grid[key].as_f64() != Some(value) {
            return Err(format!("ECHMAP02 projection metadata mismatch: {key}"));
        }
    }
    let h = &raw.header;
    if !(-85.0..85.0).contains(&h.centre_latitude_deg)
        || !(-180.0..=180.0).contains(&h.centre_longitude_deg)
    {
        return Err("ECHMAP02 invalid scenario centre".into());
    }
    // Preserve the actual writer's centre-selection crop, including whole boundary hexagons.
    let lat0 = h.centre_latitude_deg.to_radians();
    for cell in &raw.cells {
        let lat = cell.latitude.to_radians();
        let dl = (cell.longitude - h.centre_longitude_deg).to_radians();
        let angle = (lat0.sin() * lat.sin() + lat0.cos() * lat.cos() * dl.cos())
            .clamp(-1.0, 1.0)
            .acos();
        let scale = if angle.abs() < 1e-12 {
            1.0
        } else {
            angle / angle.sin()
        };
        let x = h.earth_radius_m * scale * lat.cos() * dl.sin();
        let y =
            h.earth_radius_m * scale * (lat0.cos() * lat.sin() - lat0.sin() * lat.cos() * dl.cos());
        if !x.is_finite()
            || !y.is_finite()
            || x.abs() > h.width_m / 2.0 + 0.02
            || y.abs() > h.height_m / 2.0 + 0.02
        {
            return Err("ECHMAP02 cell centre outside regional crop".into());
        }
        for (fraction, quantized) in cell.cover_fractions.iter().zip(cell.cover_q) {
            if (fraction - f64::from(quantized) / 255.0).abs() > 1.0 / 255.0 + 1e-10 {
                return Err(
                    "ECHMAP02 cover quantization disagrees with continuous fraction".into(),
                );
            }
        }
    }
    Ok(())
}

type Corner = (i64, i64);
type Edge = (Corner, Corner);
const CORNER_OFFSETS: [Corner; 6] = [(1, 1), (0, 2), (-1, 1), (-1, -1), (0, -2), (1, -1)];
fn edge(a: Corner, b: Corner) -> Edge {
    if a < b { (a, b) } else { (b, a) }
}

/// Match the supplied macro union polygons against the exact exposed edges of their
/// stored member cells. This validates crop parents and holes without inventing a
/// regular macro hexagon or assuming a fixed active child count.
fn validate_geometry(raw: &Map, geometry: &Value) -> Result<(), String> {
    if geometry["type"] != "FeatureCollection" {
        return Err("ECHMAP02 invalid macro FeatureCollection".into());
    }
    let features = geometry["features"]
        .as_array()
        .ok_or("ECHMAP02 missing macro features")?;
    if features.len() != raw.macros.len() {
        return Err("ECHMAP02 macro geometry count mismatch".into());
    }
    let mut seen = BTreeSet::new();
    for feature in features {
        let properties = &feature["properties"];
        let id = number(properties, "macro_index")?;
        let parent = raw
            .macros
            .get(id as usize)
            .ok_or("ECHMAP02 geometry parent out of range")?;
        if feature["type"] != "Feature"
            || feature["id"].as_u64() != Some(u64::from(id))
            || !seen.insert(id)
            || properties["lattice_a"].as_i64() != Some(i64::from(parent.lattice_a))
            || properties["lattice_b"].as_i64() != Some(i64::from(parent.lattice_b))
            || properties["center_q"].as_i64() != Some(i64::from(parent.center_q))
            || properties["center_r"].as_i64() != Some(i64::from(parent.center_r))
            || properties["complete"].as_bool() != Some(parent.complete)
            || properties["members"] != serde_json::json!(parent.members)
        {
            return Err("ECHMAP02 macro geometry identity/membership mismatch".into());
        }
        let mut expected = BTreeSet::new();
        for &member in &parent.members {
            let cell = &raw.cells[member as usize]; // decoder has validated every local index
            let x = 2 * i64::from(cell.col) + i64::from(cell.row & 1);
            let y = 3 * i64::from(cell.row);
            let corners = CORNER_OFFSETS.map(|(dx, dy)| (x + dx, y + dy));
            for i in 0..6 {
                let e = edge(corners[i], corners[(i + 1) % 6]);
                if !expected.insert(e) {
                    expected.remove(&e);
                }
            }
        }
        let mut actual = BTreeSet::new();
        let geom = &feature["geometry"];
        match geom["type"].as_str() {
            Some("Polygon") => polygon_edges(&geom["coordinates"], &raw.header, &mut actual)?,
            Some("MultiPolygon") => {
                for polygon in geom["coordinates"]
                    .as_array()
                    .ok_or("ECHMAP02 invalid multipolygon")?
                {
                    polygon_edges(polygon, &raw.header, &mut actual)?;
                }
            }
            _ => return Err("ECHMAP02 invalid macro geometry type".into()),
        }
        if actual != expected {
            return Err("ECHMAP02 macro polygon differs from member hexagon union".into());
        }
    }
    Ok(())
}
fn polygon_edges(polygon: &Value, h: &Header, output: &mut BTreeSet<Edge>) -> Result<(), String> {
    let rings = polygon.as_array().ok_or("ECHMAP02 invalid macro polygon")?;
    if rings.is_empty() {
        return Err("ECHMAP02 empty macro polygon".into());
    }
    let scale_radius = h.earth_radius_m * h.true_scale_latitude_deg.to_radians().cos();
    let xunit = 3f64.sqrt() * h.projected_micro_side_m / 2.0;
    let yunit = h.projected_micro_side_m / 2.0;
    for ring in rings {
        let points = ring.as_array().ok_or("ECHMAP02 invalid macro ring")?;
        if points.len() < 4 || points.first() != points.last() {
            return Err("ECHMAP02 unclosed macro ring".into());
        }
        let mut corners = Vec::with_capacity(points.len());
        for point in points {
            let coords = point
                .as_array()
                .ok_or("ECHMAP02 invalid macro coordinate")?;
            if coords.len() != 2 {
                return Err("ECHMAP02 expected longitude/latitude pair".into());
            }
            let lon = coords[0]
                .as_f64()
                .ok_or("ECHMAP02 invalid macro longitude")?;
            let lat = coords[1]
                .as_f64()
                .ok_or("ECHMAP02 invalid macro latitude")?;
            let x = scale_radius * lon.to_radians();
            let y = scale_radius
                * (std::f64::consts::FRAC_PI_4 + lat.to_radians() / 2.0)
                    .tan()
                    .ln();
            let cx = ((x - h.origin_x_m) / xunit).round();
            let cy = ((y - h.origin_y_m) / yunit).round();
            if !x.is_finite()
                || !y.is_finite()
                || !(-180.0..=180.0).contains(&lon)
                || !(-90.0..90.0).contains(&lat)
                || (x - h.origin_x_m - cx * xunit).abs() > 0.02
                || (y - h.origin_y_m - cy * yunit).abs() > 0.02
            {
                return Err("ECHMAP02 macro vertex is not on the source micro lattice".into());
            }
            corners.push((cx as i64, cy as i64));
        }
        for pair in corners.windows(2) {
            let e = edge(pair[0], pair[1]);
            if e.0 == e.1 || !output.insert(e) {
                return Err("ECHMAP02 duplicate or degenerate macro boundary edge".into());
            }
        }
    }
    Ok(())
}

pub(super) fn validate_sidecars(
    map: &ImportedMap,
    membership: &Value,
    catalogue: &Value,
    rules: &Value,
) -> Result<(), String> {
    if map.metadata["terrain_catalogue"] != "terrain_catalogue.json"
        || map.metadata["rules"] != "terrain_rules_used.json"
        || membership["hierarchy_id"] != HIERARCHY_ID
        || membership["axial_origin"] != serde_json::json!([0, 0])
        || membership["basis_a"] != serde_json::json!([9, 8])
        || membership["basis_b"] != serde_json::json!([-8, 17])
        || membership["radius"] != 8
        || membership["complete_size"] != 217
        || membership["global_seam_ready"] != false
    {
        return Err("ECHMAP02 invalid sidecar identity/hierarchy".into());
    }
    let mut cells: Vec<_> = map
        .cells
        .values()
        .map(|c| {
            c.hybrid
                .as_ref()
                .ok_or("ECHMAP02 missing hybrid attributes")
        })
        .collect::<Result<_, _>>()?;
    cells.sort_by_key(|c| c.local_index);
    let parents = membership["macros"]
        .as_array()
        .ok_or("ECHMAP02 missing sidecar macro records")?;
    if parents.len() != map.macro_details.len() {
        return Err("ECHMAP02 sidecar macro count mismatch".into());
    }
    for (index, record) in parents.iter().enumerate() {
        let parent = map
            .macro_details
            .get(&(index as u32))
            .ok_or("ECHMAP02 missing parent")?;
        let global_ids: Vec<_> = parent
            .members
            .iter()
            .map(|&i| cells[i as usize].global_id)
            .collect();
        if record["macro_index"] != parent.macro_index
            || record["lattice_a"] != parent.lattice_a
            || record["lattice_b"] != parent.lattice_b
            || record["center_q"] != parent.center_q
            || record["center_r"] != parent.center_r
            || record["complete"] != parent.complete
            || record["members"] != serde_json::json!(parent.members)
            || record["member_global_ids"] != serde_json::json!(global_ids)
        {
            return Err("ECHMAP02 sidecar membership disagrees with binary".into());
        }
    }
    if catalogue["catalogue_id"] != "echelon-hybrid-terrain-v2"
        || catalogue["version"] != 1
        || catalogue["component_ids"]
            != serde_json::json!({
                "landform_id":{"0":"Plains","1":"Hills","2":"Mountains"},
                "natural_cover_id":{"0":"Open","1":"Forest","2":"Wetland","3":"Bare/Rocky"},
                "urban_id":{"0":"None","1":"Town/Light Urban","2":"City/Dense Urban"},
                "special_surface_id":{"0":"None","1":"Water","2":"Permanent Snow/Ice"}
            })
    {
        return Err("ECHMAP02 unknown hybrid terrain catalogue".into());
    }
    if catalogue["terrain_ids"].as_object().map_or(0, |v| v.len()) != TERRAIN_LABELS.len() {
        return Err("ECHMAP02 unexpected terrain catalogue size".into());
    }
    for (i, label) in TERRAIN_LABELS.iter().enumerate() {
        if catalogue["terrain_ids"][i.to_string()] != *label {
            return Err("ECHMAP02 terrain catalogue label mismatch".into());
        }
    }
    let policy = ClassificationPolicy::from_metadata(&map.metadata)?;
    let mut supported_rules = policy.rules();
    if matches!(policy, ClassificationPolicy::ItalyV3(_)) {
        supported_rules["urban"] = map.metadata["candidate"]["urban_policy"].clone();
    }
    if rules != &supported_rules {
        return Err(
            "ECHMAP02 terrain rules differ from the scenario's supported classification".into(),
        );
    }
    Ok(())
}

/// V2 retains its immutable rules; V3 must carry a complete explicit urban policy.
#[derive(Clone, Copy, Debug, PartialEq)]
enum ClassificationPolicy {
    V2,
    ItalyV3(UrbanPolicy),
}

impl ClassificationPolicy {
    fn from_metadata(metadata: &Value) -> Result<Self, String> {
        let candidate = &metadata["candidate"];
        if candidate.is_null() {
            return Ok(Self::V2);
        }
        if candidate["schema_version"] != 1 {
            return Err("unsupported Northern Italy candidate schema".into());
        }
        match candidate.get("scenario_version") {
            None => Ok(Self::V2),
            Some(version) if version == 3 => {
                let policy = UrbanPolicy::decode(&candidate["urban_policy"])?;
                // Python verifies this SHA-256 against canonical policy JSON. Runtime
                // validates the exact policy/rules equality and hash shape without a
                // new cryptographic dependency or a competing SHA implementation.
                if !candidate["urban_policy_sha256"]
                    .as_str()
                    .is_some_and(|hash| {
                        hash.len() == 64
                            && hash
                                .bytes()
                                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                    })
                {
                    return Err("missing or invalid V3 urban policy identity".into());
                }
                Ok(Self::ItalyV3(policy))
            }
            _ => Err("unsupported Northern Italy candidate scenario version".into()),
        }
    }

    fn rules(self) -> Value {
        let mut rules = serde_json::json!({
        "version":1, "mountains":{"mean_elevation_m":1200.0,"relief_m":500.0},
        "hills":{"mean_elevation_m":450.0,"relief_m":180.0},
        "natural_cover":{"forest_nonwater":0.3,"wetland_nonwater":0.2,"bare_nonwater":0.5},
        "urban":{"town_nonwater":0.1,"city_nonwater":0.35,"city_min_component":2},
        "special":{"water_total":0.6,"snow_nonwater":0.5}
        });
        if let Self::ItalyV3(policy) = self {
            rules["version"] = Value::from(2);
            rules["urban"] = serde_json::json!(policy);
        }
        rules
    }

    fn town(self, total: f64, nonwater: f64, special: u8) -> bool {
        match self {
            Self::V2 => nonwater >= 0.1,
            Self::ItalyV3(policy) => {
                special == 0 && policy.fraction(total, nonwater) >= policy.town_threshold
            }
        }
    }

    fn dense(self, total: f64, nonwater: f64, special: u8) -> bool {
        special == 0
            && match self {
                Self::V2 => nonwater >= 0.35,
                Self::ItalyV3(policy) => policy.fraction(total, nonwater) >= policy.city_threshold,
            }
    }

    fn minimum_city_component(self) -> usize {
        match self {
            Self::V2 => 2,
            Self::ItalyV3(policy) => policy.city_min_component,
        }
    }
}

fn validate_classification(cells: &[&Cell], policy: ClassificationPolicy) -> Result<(), String> {
    let by_axial: BTreeMap<_, _> = cells
        .iter()
        .enumerate()
        .map(|(i, c)| {
            (
                (
                    i64::from(c.col) - (i64::from(c.row) - i64::from(c.row & 1)) / 2,
                    i64::from(c.row),
                ),
                i,
            )
        })
        .collect();
    let neighbors = |c: &Cell| {
        let q = i64::from(c.col) - (i64::from(c.row) - i64::from(c.row & 1)) / 2;
        let r = i64::from(c.row);
        [
            (q + 1, r),
            (q - 1, r),
            (q, r + 1),
            (q, r - 1),
            (q + 1, r - 1),
            (q - 1, r + 1),
        ]
    };
    let mut expected_urban = vec![0; cells.len()];
    let mut uncertain = vec![false; cells.len()];
    let mut dense = BTreeSet::new();
    for (index, cell) in cells.iter().enumerate() {
        let f = cell.cover_fractions;
        let nonwater = 1.0 - f[5];
        let fraction = |i: usize| {
            if nonwater > 1e-12 {
                f[i] / nonwater
            } else {
                0.0
            }
        };
        let landform = if cell.relief_m >= 500.0 || cell.elev_mean_m >= 1200.0 {
            2
        } else if cell.relief_m >= 180.0 || cell.elev_mean_m >= 450.0 {
            1
        } else {
            0
        };
        let natural = if fraction(4) >= 0.2 {
            2
        } else if fraction(2) >= 0.3 {
            1
        } else if fraction(6) >= 0.5 {
            3
        } else {
            0
        };
        let special = if f[5] >= 0.6 {
            1
        } else if fraction(7) >= 0.5 {
            2
        } else {
            0
        };
        if (
            cell.landform_id,
            cell.natural_cover_id,
            cell.special_surface_id,
        ) != (landform, natural, special)
        {
            return Err(
                "ECHMAP02 hybrid components disagree with source rules and measured attributes"
                    .into(),
            );
        }
        expected_urban[index] = u8::from(policy.town(f[0], fraction(0), special));
        if policy.dense(f[0], fraction(0), special) {
            dense.insert(index);
        }
        // Largest remainder, channel-order ties, as in map_v2/terrain.py.
        let total: f64 = f.iter().sum();
        let scaled = f.map(|v| 255.0 * v / total);
        let mut quantized = scaled.map(|v| v.floor() as u8);
        let used: usize = quantized.iter().map(|v| usize::from(*v)).sum();
        if used > 255 || 255 - used > 8 {
            return Err("ECHMAP02 invalid quantized fractions".into());
        }
        let mut order = [0usize, 1, 2, 3, 4, 5, 6, 7];
        order.sort_by(|&a, &b| {
            (scaled[b] - f64::from(quantized[b]))
                .total_cmp(&(scaled[a] - f64::from(quantized[a])))
                .then(a.cmp(&b))
        });
        for i in order.into_iter().take(255 - used) {
            quantized[i] += 1;
        }
        if quantized != cell.cover_q {
            return Err("ECHMAP02 largest-remainder cover quantization mismatch".into());
        }
    }
    while let Some(seed) = dense.pop_first() {
        let mut component = vec![seed];
        let mut cursor = 0;
        let mut cropped = false;
        while cursor < component.len() {
            for coord in neighbors(cells[component[cursor]]) {
                if let Some(&i) = by_axial.get(&coord) {
                    if dense.remove(&i) {
                        component.push(i);
                    }
                } else {
                    cropped = true;
                }
            }
            cursor += 1;
        }
        let city = component.len() >= policy.minimum_city_component();
        for index in component {
            if city {
                expected_urban[index] = 2;
            }
            uncertain[index] = cropped;
        }
    }
    for (i, cell) in cells.iter().enumerate() {
        if expected_urban[i] != 0
            && neighbors(cell)
                .iter()
                .any(|coord| !by_axial.contains_key(coord))
        {
            uncertain[i] = true;
        }
        if (cell.urban_id, cell.settlement_boundary_uncertain) != (expected_urban[i], uncertain[i])
        {
            return Err(
                "ECHMAP02 urban component or crop uncertainty disagrees with source rules".into(),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod policy_tests {
    use super::*;

    fn v3() -> ClassificationPolicy {
        ClassificationPolicy::ItalyV3(UrbanPolicy::decode(&serde_json::json!({
            "policy_version":1,"metric":"combined-built-proxy-v1","denominator":"whole_hex",
            "town_threshold":0.4,"city_threshold":0.6,"city_min_component":2,"missing_coverage":"reject"
        })).unwrap())
    }

    fn cell(col: u32, built: f64, water: f64, urban: u8) -> Cell {
        let fractions = [built, 0., 0., 1. - built - water, 0., water, 0., 0.];
        let scaled = fractions.map(|v| v * 255. / fractions.iter().sum::<f64>());
        let mut quantized = scaled.map(|v| v.floor() as u8);
        let remaining = 255 - quantized.iter().map(|&n| usize::from(n)).sum::<usize>();
        let mut order = [0, 1, 2, 3, 4, 5, 6, 7];
        order.sort_by(|&a, &b| {
            (scaled[b] - f64::from(quantized[b]))
                .total_cmp(&(scaled[a] - f64::from(quantized[a])))
                .then(a.cmp(&b))
        });
        for i in order.into_iter().take(remaining) {
            quantized[i] += 1;
        }
        Cell {
            global_id: 0,
            local_index: 0,
            row: 10,
            col,
            macro_index: 0,
            center_x_m: 0.,
            center_y_m: 0.,
            longitude: 0.,
            latitude: 0.,
            elev_mean_m: 0.,
            elev_min_m: 0.,
            elev_max_m: 0.,
            relief_m: 0.,
            cover_fractions: fractions,
            cover_q: quantized,
            road_class: 0,
            rail_class: 0,
            river_class: 0,
            landform_id: 0,
            natural_cover_id: 0,
            urban_id: urban,
            special_surface_id: u8::from(water >= 0.6),
            terrain_id: 0,
            settlement_boundary_uncertain: urban > 0,
        }
    }

    #[test]
    fn v3_urban_thresholds_require_total_area_and_exclude_special_surfaces() {
        let policy = v3();
        for built in [0.24, 0.27, 0.31, 0.399999] {
            assert!(validate_classification(&[&cell(10, built, 0., 0)], policy).is_ok());
            assert!(validate_classification(&[&cell(10, built, 0., 1)], policy).is_err());
        }
        for built in [0.4, 0.44, 0.599999] {
            assert!(validate_classification(&[&cell(10, built, 0., 1)], policy).is_ok());
        }
        // 24% total, 48% of land: a shore cell cannot become a town.
        assert!(validate_classification(&[&cell(10, 0.24, 0.5, 0)], policy).is_ok());
        assert!(validate_classification(&[&cell(10, 0.4, 0.6, 0)], policy).is_ok());
        assert!(!policy.town(0.4, 0.8, 2));
    }

    #[test]
    fn v3_dense_city_requires_two_connected_qualifying_cells() {
        let policy = v3();
        assert!(validate_classification(&[&cell(10, 0.6, 0., 1)], policy).is_ok());
        assert!(validate_classification(&[&cell(10, 0.6, 0., 2)], policy).is_err());
        assert!(
            validate_classification(&[&cell(10, 0.6, 0., 2), &cell(11, 0.6, 0., 2)], policy)
                .is_ok()
        );
        assert!(
            validate_classification(&[&cell(10, 0.6, 0., 2), &cell(12, 0.6, 0., 2)], policy)
                .is_err()
        );
    }

    #[test]
    fn v2_classification_is_preserved_and_v3_requires_explicit_identity() {
        let v2 = ClassificationPolicy::V2;
        assert!(validate_classification(&[&cell(10, 0.1, 0., 1)], v2).is_ok());
        assert!(
            validate_classification(&[&cell(10, 0.35, 0., 2), &cell(11, 0.35, 0., 2)], v2).is_ok()
        );
        for metadata in [
            serde_json::json!({}),
            serde_json::json!({"candidate":{"schema_version":1}}),
        ] {
            assert_eq!(ClassificationPolicy::from_metadata(&metadata).unwrap(), v2);
        }
        let metadata = serde_json::json!({"candidate":{"schema_version":1,"scenario_version":3,
            "urban_policy":v3().rules()["urban"],"urban_policy_sha256":"0".repeat(64)}});
        assert_eq!(
            ClassificationPolicy::from_metadata(&metadata).unwrap(),
            v3()
        );
        assert!(
            ClassificationPolicy::from_metadata(
                &serde_json::json!({"candidate":{"schema_version":1,"scenario_version":3}})
            )
            .is_err()
        );
        for version in [
            serde_json::json!(2),
            serde_json::json!(null),
            serde_json::json!("3"),
        ] {
            assert!(ClassificationPolicy::from_metadata(&serde_json::json!({"candidate":{"schema_version":1,"scenario_version":version}})).is_err());
        }
        assert_eq!(v2.rules()["version"], 1);
        assert_eq!(v2.rules()["urban"]["town_nonwater"], 0.1);
        assert_eq!(v3().rules()["version"], 2);
        assert_eq!(v3().rules()["urban"]["city_threshold"], 0.6);
    }

    #[test]
    fn v3_classification_uses_the_effective_denominator_and_thresholds() {
        let ClassificationPolicy::ItalyV3(mut policy) = v3() else {
            panic!("V3 fixture");
        };
        assert!(!v3().town(0.3, 0.6, 0));
        policy.denominator = crate::candidate_urban::UrbanDenominator::Nonwater;
        assert!(ClassificationPolicy::ItalyV3(policy).town(0.3, 0.6, 0));
        policy.town_threshold = 0.5;
        policy.city_threshold = 0.7;
        assert!(!ClassificationPolicy::ItalyV3(policy).town(0.44, 0.44, 0));
        assert!(!ClassificationPolicy::ItalyV3(policy).dense(0.6, 0.6, 0));
    }
}
