//! Validated modern population and named places for the offline Italy candidate.
//! These observations are descriptive map data and confer no simulation effects.
use crate::imported_map::ImportedMap;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Clone, Debug)]
/// Descriptive resident counts and GeoNames associations for one loaded cell.
pub struct CandidateCell {
    pub population_2020: f64,
    pub population_rounded: u64,
    pub population_valid_fraction: f64,
    pub settlement_ids: Vec<u64>,
    pub label_settlement_id: Option<u64>,
    /// Retains country portions and allocation attributes without reinterpretation.
    pub source: Value,
}

#[derive(Clone, Debug)]
/// One stable named place; its population is never added to the resident raster.
pub struct CandidateSettlement {
    pub global_id: u32,
    pub name: String,
    /// GeoNames identifiers, coordinates, alternate names and ranking evidence.
    pub source: Value,
}

#[derive(Clone, Debug)]
/// Validated, independently versioned candidate observations keyed by stable IDs.
pub struct CandidateData {
    pub cells: BTreeMap<u32, CandidateCell>,
    pub settlements: BTreeMap<u64, CandidateSettlement>,
    /// Mandatory named geographic associations for V3; absent in the first candidate.
    pub places: Option<crate::candidate_places::CandidatePlaces>,
    /// Complete source coverage and denominator audit for V3; empty for older candidates.
    pub urban_observations: BTreeMap<u32, crate::candidate_urban::UrbanObservation>,
}

fn positive(value: &Value, key: &str) -> Result<f64, String> {
    value[key]
        .as_f64()
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| format!("invalid candidate {key}"))
}
fn identifier(value: &Value, key: &str) -> Result<u64, String> {
    value[key]
        .as_u64()
        .ok_or_else(|| format!("invalid candidate {key}"))
}
fn records<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    value[key]
        .as_array()
        .ok_or_else(|| format!("missing candidate {key}"))
}

impl CandidateData {
    /// Load the required candidate sidecar without invoking offline processing.
    pub fn load(directory: &Path, map: &ImportedMap) -> Result<Self, String> {
        let text = std::fs::read_to_string(directory.join("candidate-data.json"))
            .map_err(|e| format!("candidate population/settlements unavailable: {e}"))?;
        let mut data = Self::decode(&text, map)?;
        if map.metadata["candidate"]["scenario_version"] == 3 {
            data.places = Some(crate::candidate_places::CandidatePlaces::load(
                directory, map, &data,
            )?);
            data.urban_observations = crate::candidate_urban::load_observations(directory, map)?;
        }
        Ok(data)
    }

    /// Validate footprint identity, allocation, references and point-in-hex geometry.
    pub fn decode(text: &str, map: &ImportedMap) -> Result<Self, String> {
        let value: Value =
            serde_json::from_str(text).map_err(|e| format!("candidate data JSON: {e}"))?;
        if value["schema_version"] != 1
            || value["population_epoch"] != 2020
            || value.get("historical_population") != Some(&Value::Null)
        {
            return Err(
                "unsupported candidate data schema/epoch; expected unscaled 2020 population".into(),
            );
        }
        let expected: BTreeSet<_> = map.cells.values().map(|c| c.global_id).collect();
        let geometry: BTreeMap<_, _> = map
            .cells
            .values()
            .filter_map(|c| c.hybrid.as_ref().map(|h| (c.global_id, h)))
            .collect();
        let mut cells = BTreeMap::new();
        let mut previous = None;
        for record in records(&value, "cells")? {
            let id = u32::try_from(identifier(record, "global_id")?)
                .map_err(|_| "candidate cell ID exceeds u32")?;
            if !expected.contains(&id) || previous.is_some_and(|p| p >= id) {
                return Err("candidate cells must be unique, sorted loaded global IDs".into());
            }
            previous = Some(id);
            let population = positive(record, "population_2020")?;
            let rounded = identifier(record, "population_rounded")?;
            let coverage = positive(record, "population_valid_fraction")?;
            let countries = record["country_population_2020"]
                .as_object()
                .ok_or("missing candidate country population")?;
            let mut sum = 0.0;
            for (country, amount) in countries {
                if country != "UNASSIGNED"
                    && (country.len() != 3 || !country.bytes().all(|b| b.is_ascii_uppercase()))
                {
                    return Err("invalid candidate country code".into());
                }
                sum += amount
                    .as_f64()
                    .filter(|n| n.is_finite() && *n >= 0.0)
                    .ok_or("invalid country population")?;
            }
            if coverage > 1.0
                || (sum - population).abs() > (population * 1e-9).max(1e-6)
                || (rounded as f64 - population).abs() > 1.000001
            {
                return Err("candidate population coverage/allocation/rounding mismatch".into());
            }
            let ids: Vec<_> = records(record, "settlement_ids")?
                .iter()
                .map(|v| v.as_u64().ok_or("invalid settlement ID"))
                .collect::<Result<_, _>>()?;
            if ids.windows(2).any(|p| p[0] >= p[1]) {
                return Err("candidate settlement references must be sorted and unique".into());
            }
            let label = if record.get("label_settlement_id") == Some(&Value::Null) {
                None
            } else {
                Some(identifier(record, "label_settlement_id")?)
            };
            if label.is_some_and(|l| !ids.contains(&l)) {
                return Err("candidate label is not a settlement in its cell".into());
            }
            cells.insert(
                id,
                CandidateCell {
                    population_2020: population,
                    population_rounded: rounded,
                    population_valid_fraction: coverage,
                    settlement_ids: ids,
                    label_settlement_id: label,
                    source: record.clone(),
                },
            );
        }
        if cells.len() != expected.len() {
            return Err("candidate observations omit loaded cells".into());
        }
        let mut settlements = BTreeMap::new();
        let mut previous = None;
        for record in records(&value, "settlements")? {
            let id = identifier(record, "geoname_id")?;
            let global_id = u32::try_from(identifier(record, "global_id")?)
                .map_err(|_| "settlement cell ID exceeds u32")?;
            let name = record["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .ok_or("empty candidate settlement name")?;
            if id == 0
                || previous.is_some_and(|p| p >= id)
                || !expected.contains(&global_id)
                || record["ascii_name"].as_str().is_none()
                || !records(record, "alternate_names")?
                    .iter()
                    .all(Value::is_string)
                || !record["longitude"]
                    .as_f64()
                    .is_some_and(|n| n.is_finite() && (-180.0..=180.0).contains(&n))
                || !record["latitude"]
                    .as_f64()
                    .is_some_and(|n| n.is_finite() && (-90.0..=90.0).contains(&n))
            {
                return Err("invalid candidate settlement identity/name/location".into());
            }
            previous = Some(id);
            let cell = geometry
                .get(&global_id)
                .ok_or("candidate settlement requires hybrid cell geometry")?;
            let longitude = record["longitude"]
                .as_f64()
                .ok_or("missing settlement longitude")?;
            let latitude = record["latitude"]
                .as_f64()
                .ok_or("missing settlement latitude")?;
            let grid = &map.metadata["grid"];
            let radius = grid["earth_radius_m"]
                .as_f64()
                .ok_or("missing grid earth radius")?
                * grid["true_scale_latitude_deg"]
                    .as_f64()
                    .ok_or("missing grid true-scale latitude")?
                    .to_radians()
                    .cos();
            let side = grid["projected_micro_side_m"]
                .as_f64()
                .ok_or("missing grid side length")?;
            let point = (
                radius * longitude.to_radians() - cell.center_x_m,
                radius
                    * (std::f64::consts::FRAC_PI_4 + latitude.to_radians() / 2.0)
                        .tan()
                        .ln()
                    - cell.center_y_m,
            );
            let corners = [
                (1.0, 1.0),
                (0.0, 2.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
                (0.0, -2.0),
                (1.0, -1.0),
            ]
            .map(|(x, y)| (x * side * 3.0_f64.sqrt() / 2.0, y * side / 2.0));
            if (0..6).any(|i| {
                let a = corners[i];
                let b = corners[(i + 1) % 6];
                (b.0 - a.0) * (point.1 - a.1) - (b.1 - a.1) * (point.0 - a.0) < -side * 0.001
            }) {
                return Err("candidate settlement point lies outside assigned hex".into());
            }
            settlements.insert(
                id,
                CandidateSettlement {
                    global_id,
                    name: name.into(),
                    source: record.clone(),
                },
            );
        }
        let mut referenced = BTreeSet::new();
        for (&id, cell) in &cells {
            for place in &cell.settlement_ids {
                if !referenced.insert(*place)
                    || settlements.get(place).is_none_or(|s| s.global_id != id)
                {
                    return Err("candidate settlement assigned twice or to wrong cell".into());
                }
            }
        }
        if referenced.len() != settlements.len() {
            return Err("candidate has unassigned settlements".into());
        }
        Ok(Self {
            cells,
            settlements,
            places: None,
            urban_observations: BTreeMap::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn population_and_settlement_exports_fail_closed() {
        let map = ImportedMap::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let mut ids: Vec<_> = map.cells.values().map(|c| c.global_id).collect();
        ids.sort_unstable();
        let cells:Vec<_>=ids.iter().map(|id|serde_json::json!({"global_id":id,"population_2020":12.5,"population_rounded":13,
            "population_valid_fraction":1.0,"country_population_2020":{"ITA":12.5},"settlement_ids":[],"label_settlement_id":null})).collect();
        let center = map
            .cells
            .values()
            .find(|c| c.global_id == ids[0])
            .unwrap()
            .hybrid
            .as_ref()
            .unwrap();
        let mut valid = serde_json::json!({"schema_version":1,"population_epoch":2020,"historical_population":null,"cells":cells,"settlements":[{
            "geoname_id":17,"global_id":ids[0],"name":"Synthetic place","ascii_name":"Synthetic place","alternate_names":[],
            "longitude":center.longitude,"latitude":center.latitude
        }]});
        valid["cells"][0]["settlement_ids"] = serde_json::json!([17]);
        valid["cells"][0]["label_settlement_id"] = Value::from(17);
        assert!(CandidateData::decode(&valid.to_string(), &map).is_ok());
        for mode in 0..6 {
            let mut bad = valid.clone();
            match mode {
                0 => bad["cells"][0]["population_2020"] = Value::from(-1),
                1 => bad["cells"][0]["country_population_2020"]["ITA"] = Value::from(0),
                2 => bad["cells"][0]["population_valid_fraction"] = Value::from(1.1),
                3 => bad["cells"][0]["settlement_ids"] = serde_json::json!([99]),
                4 => bad["cells"][0]["global_id"] = Value::from(0),
                _ => bad["settlements"][0]["longitude"] = Value::from(0),
            }
            assert!(
                CandidateData::decode(&bad.to_string(), &map).is_err(),
                "mode {mode}"
            );
        }
    }
}
