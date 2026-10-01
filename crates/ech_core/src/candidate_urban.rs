//! Versioned urban policy and auditable source measurements for Northern Italy V3.
use crate::imported_map::ImportedMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

/// Area used as the denominator of the combined built-up proxy.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UrbanDenominator {
    WholeHex,
    Nonwater,
}

/// Supported source conversion, independent of the configurable classification thresholds.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub enum UrbanMetric {
    #[serde(rename = "combined-built-proxy-v1")]
    CombinedBuiltProxyV1,
}

/// Missing input cannot be silently treated as observed unbuilt land.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MissingCoverage {
    Reject,
}

/// Explicit effective classification policy carried by both metadata and rules.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct UrbanPolicy {
    pub policy_version: u32,
    pub metric: UrbanMetric,
    pub denominator: UrbanDenominator,
    pub town_threshold: f64,
    pub city_threshold: f64,
    pub city_min_component: usize,
    pub missing_coverage: MissingCoverage,
}

impl UrbanPolicy {
    pub fn decode(value: &Value) -> Result<Self, String> {
        let policy: Self =
            serde_json::from_value(value.clone()).map_err(|e| format!("V3 urban policy: {e}"))?;
        if policy.policy_version != 1
            || !policy.town_threshold.is_finite()
            || !policy.city_threshold.is_finite()
            || policy.town_threshold < 0.
            || policy.town_threshold >= policy.city_threshold
            || policy.city_threshold > 1.
            || !(1..=217).contains(&policy.city_min_component)
        {
            return Err("invalid V3 urban thresholds or component bound".into());
        }
        Ok(policy)
    }

    pub fn fraction(self, whole_hex: f64, nonwater: f64) -> f64 {
        match self.denominator {
            UrbanDenominator::WholeHex => whole_hex,
            UrbanDenominator::Nonwater => nonwater,
        }
    }
}

/// Source and combined fractions; these values never add residents or change cover.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UrbanObservation {
    pub global_id: u32,
    pub combined_whole_hex_fraction: f64,
    pub combined_nonwater_fraction: Option<f64>,
    pub esa_urban_whole_hex_fraction: f64,
    pub ghs_built_whole_hex_fraction: f64,
    pub landcover_valid_fraction: f64,
    pub built_valid_fraction: f64,
    pub unknown_landcover_fraction: f64,
    pub water_fraction: f64,
}

/// Validate the complete independently versioned audit sidecar against the binary.
pub fn load_observations(
    directory: &Path,
    map: &ImportedMap,
) -> Result<BTreeMap<u32, UrbanObservation>, String> {
    #[derive(Deserialize)]
    struct Document {
        schema_version: u32,
        cells: Vec<UrbanObservation>,
    }
    let text = std::fs::read_to_string(directory.join("urban-observations.json"))
        .map_err(|e| format!("V3 urban observations unavailable: {e}"))?;
    let document: Document =
        serde_json::from_str(&text).map_err(|e| format!("V3 urban observations: {e}"))?;
    if document.schema_version != 1 {
        return Err("unsupported urban observations schema".into());
    }
    let cells: BTreeMap<_, _> = map.cells.values().map(|c| (c.global_id, c)).collect();
    let mut result = BTreeMap::new();
    let mut previous = None;
    for observation in document.cells {
        let id = observation.global_id;
        let hybrid = cells
            .get(&id)
            .and_then(|c| c.hybrid.as_ref())
            .ok_or("urban observation references unknown hybrid cell")?;
        if previous.is_some_and(|p| p >= id) {
            return Err("urban observations must have sorted unique loaded IDs".into());
        }
        previous = Some(id);
        observation.validate(hybrid.cover_fractions[0], hybrid.cover_fractions[5])?;
        result.insert(id, observation);
    }
    if result.len() != cells.len() {
        return Err("urban observations omit loaded cells".into());
    }
    Ok(result)
}

impl UrbanObservation {
    fn validate(&self, built: f64, water: f64) -> Result<(), String> {
        const TOLERANCE: f64 = 2e-6;
        let measurements = [
            self.combined_whole_hex_fraction,
            self.esa_urban_whole_hex_fraction,
            self.ghs_built_whole_hex_fraction,
            self.landcover_valid_fraction,
            self.built_valid_fraction,
            self.unknown_landcover_fraction,
            self.water_fraction,
        ];
        if measurements
            .iter()
            .any(|v| !v.is_finite() || *v < 0. || *v > 1. + TOLERANCE)
            || self
                .combined_nonwater_fraction
                .is_some_and(|v| !v.is_finite() || !(0. ..=1. + TOLERANCE).contains(&v))
            || self.landcover_valid_fraction < 1. - TOLERANCE
            || self.built_valid_fraction < 1. - TOLERANCE
            || self.unknown_landcover_fraction > TOLERANCE
            || (self.combined_whole_hex_fraction - built).abs() > TOLERANCE
            || (self.water_fraction - water).abs() > TOLERANCE
        {
            return Err(
                "V3 urban observation has missing coverage or disagrees with binary measurements"
                    .into(),
            );
        }
        let nonwater = 1. - water;
        match (nonwater > 1e-12, self.combined_nonwater_fraction) {
            (true, Some(value)) if (value - built / nonwater).abs() <= TOLERANCE => Ok(()),
            (false, None) => Ok(()),
            _ => Err("urban nonwater fraction or missing denominator is inconsistent".into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn configurable_policy_checks_order_units_and_bounds() {
        let policy = json!({"policy_version":1,"metric":"combined-built-proxy-v1","denominator":"whole_hex","town_threshold":0.35,"city_threshold":0.55,"city_min_component":2,"missing_coverage":"reject"});
        assert!(UrbanPolicy::decode(&policy).is_ok());
        for (field, value) in [
            ("town_threshold", json!(-0.1)),
            ("city_threshold", json!(1.1)),
            ("town_threshold", json!(0.55)),
            ("denominator", json!("unknown")),
            ("metric", json!("population")),
            ("missing_coverage", json!("zero")),
            ("city_min_component", json!(0)),
        ] {
            let mut bad = policy.clone();
            bad[field] = value;
            assert!(UrbanPolicy::decode(&bad).is_err());
        }
    }
    #[test]
    fn observed_coverage_and_zero_denominator_are_explicit() {
        let mut observation = UrbanObservation {
            global_id: 1,
            combined_whole_hex_fraction: 0.3,
            combined_nonwater_fraction: Some(0.6),
            esa_urban_whole_hex_fraction: 0.3,
            ghs_built_whole_hex_fraction: 0.2,
            landcover_valid_fraction: 1.,
            built_valid_fraction: 1.,
            unknown_landcover_fraction: 0.,
            water_fraction: 0.5,
        };
        assert!(observation.validate(0.3, 0.5).is_ok());
        observation.built_valid_fraction = 0.99;
        assert!(observation.validate(0.3, 0.5).is_err());
        observation.built_valid_fraction = 1.;
        observation.combined_whole_hex_fraction = 0.;
        observation.water_fraction = 1.;
        observation.combined_nonwater_fraction = None;
        assert!(observation.validate(0., 1.).is_ok());
        observation.combined_nonwater_fraction = Some(0.);
        assert!(observation.validate(0., 1.).is_err());
    }
}
