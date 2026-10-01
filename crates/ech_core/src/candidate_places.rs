//! Validated city associations and source-supported inland lake portions.
//! Names describe geography; they never change terrain or simulation rules.

use crate::{MicroHexCoord, candidate_data::CandidateData, imported_map::ImportedMap};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// One map label and the loaded cells associated with its source place.
#[derive(Clone, Debug)]
pub struct CandidatePlace {
    pub id: String,
    pub name: String,
    pub anchor_global_id: u32,
    /// Optional exact geographic label point (longitude, latitude), separate from
    /// cell/urban membership. Legacy sidecars deliberately use the cell centre.
    pub anchor_lonlat: Option<[f64; 2]>,
    /// Cities may be point-only labels with no qualifying urban cells.
    pub member_global_ids: Vec<u32>,
    pub source_reference: String,
    pub geoname_id: Option<u64>,
    /// Source settlement ranking only; never added to population counts.
    pub source_population_for_label_rank: Option<u64>,
    /// Lake area divided by whole cell area, including supported shore portions.
    pub member_cell_fractions: BTreeMap<u32, f64>,
}

/// Immutable descriptive places and cached lookups by loaded global cell ID.
#[derive(Clone, Debug)]
pub struct CandidatePlaces {
    pub cities: Vec<CandidatePlace>,
    pub lakes: Vec<CandidatePlace>,
    city_by_cell: BTreeMap<u32, usize>,
    lake_by_cell: BTreeMap<u32, usize>,
}

#[derive(Deserialize)]
struct Document {
    schema_version: u32,
    cities: Vec<PlaceRecord>,
    lakes: Vec<PlaceRecord>,
}

#[derive(Deserialize)]
struct PlaceRecord {
    id: String,
    name: String,
    anchor_global_id: u32,
    anchor_lonlat: Option<[f64; 2]>,
    anchor_policy: Option<String>,
    member_global_ids: Vec<u32>,
    source_reference: String,
    geoname_id: Option<u64>,
    source_population_for_label_rank: Option<u64>,
    #[serde(default)]
    member_cell_fractions: Vec<LakeFraction>,
}

#[derive(Deserialize)]
struct LakeFraction {
    global_id: u32,
    fraction: f64,
}

impl CandidatePlaces {
    /// V3 requires this sidecar; loading never generates or repairs it.
    pub fn load(directory: &Path, map: &ImportedMap, data: &CandidateData) -> Result<Self, String> {
        let text = std::fs::read_to_string(directory.join("candidate-places.json"))
            .map_err(|e| format!("Northern Italy V3 named places unavailable: {e}"))?;
        Self::decode(&text, map, data)
    }

    /// Check exact source anchors, urban connectivity and measured lake portions.
    pub fn decode(text: &str, map: &ImportedMap, data: &CandidateData) -> Result<Self, String> {
        let document: Document =
            serde_json::from_str(text).map_err(|e| format!("candidate places JSON: {e}"))?;
        if document.schema_version != 1 {
            return Err("unsupported candidate places schema".into());
        }
        let cells: BTreeMap<_, _> = map
            .cells
            .iter()
            .map(|(&coord, cell)| (cell.global_id, (coord, cell)))
            .collect();
        let mut place_ids = BTreeSet::new();
        let mut cities = Vec::new();
        let mut lakes = Vec::new();
        let mut city_by_cell = BTreeMap::new();
        let mut lake_by_cell = BTreeMap::new();
        for (city, records) in [(true, document.cities), (false, document.lakes)] {
            let mut previous: Option<String> = None;
            for record in records {
                if record.id.trim().is_empty()
                    || record.id.len() > 128
                    || record.name.trim().is_empty()
                    || record.name.chars().count() > 160
                    || record.source_reference.trim().is_empty()
                    || previous.as_ref().is_some_and(|p| p >= &record.id)
                    || !place_ids.insert(record.id.clone())
                    || !cells.contains_key(&record.anchor_global_id)
                    || record.member_global_ids.windows(2).any(|p| p[0] >= p[1])
                    || record
                        .member_global_ids
                        .iter()
                        .any(|id| !cells.contains_key(id))
                {
                    return Err(
                        "invalid candidate place identity, anchor or sorted membership".into(),
                    );
                }
                previous = Some(record.id.clone());
                if let Some(point) = record.anchor_lonlat {
                    if city || record.anchor_policy.as_deref() != Some("lake_interior_point") {
                        return Err("unsupported geographic place anchor policy".into());
                    }
                    validate_anchor_point(point, record.anchor_global_id, map)?;
                } else if record.anchor_policy.is_some() {
                    return Err("geographic place anchor policy lacks its point".into());
                }
                let mut fractions = BTreeMap::new();
                if city {
                    let geoname_id = record.geoname_id.ok_or("city lacks GeoNames identity")?;
                    let source = data
                        .settlements
                        .get(&geoname_id)
                        .ok_or("city references unknown GeoNames settlement")?;
                    if record.id != format!("geonames:{geoname_id}")
                        || record.source_reference
                            != format!("https://www.geonames.org/{geoname_id}/")
                        || record.anchor_global_id != source.global_id
                        || record.name != source.name
                        || record.source_population_for_label_rank.is_none()
                        || record.source_population_for_label_rank
                            != source.source["source_population_for_label_rank"].as_u64()
                        || !record.member_cell_fractions.is_empty()
                        || (!record.member_global_ids.is_empty()
                            && !record.member_global_ids.contains(&record.anchor_global_id))
                    {
                        return Err(
                            "candidate city disagrees with its GeoNames anchor or ranking evidence"
                                .into(),
                        );
                    }
                    let mut coordinates = BTreeSet::new();
                    for id in &record.member_global_ids {
                        let (coord, cell) = cells.get(id).ok_or("city member missing")?;
                        let hybrid = cell
                            .hybrid
                            .as_ref()
                            .ok_or("city member lacks hybrid data")?;
                        if hybrid.special_surface_id != 0
                            || hybrid.urban_id == 0
                            || city_by_cell.insert(*id, cities.len()).is_some()
                        {
                            return Err(
                                "candidate city requires exclusively assigned urban land cells"
                                    .into(),
                            );
                        }
                        coordinates.insert(*coord);
                    }
                    if !connected(&coordinates) {
                        return Err("candidate city urban membership is disconnected".into());
                    }
                } else {
                    if record.geoname_id.is_some()
                        || record.source_population_for_label_rank.is_some()
                        || record.member_global_ids.is_empty()
                        || !record.member_global_ids.contains(&record.anchor_global_id)
                        || record.member_cell_fractions.len() != record.member_global_ids.len()
                    {
                        return Err("invalid candidate lake source or membership".into());
                    }
                    for (expected, portion) in record
                        .member_global_ids
                        .iter()
                        .zip(&record.member_cell_fractions)
                    {
                        let hybrid = cells
                            .get(expected)
                            .and_then(|(_, c)| c.hybrid.as_ref())
                            .ok_or("lake member lacks hybrid data")?;
                        if portion.global_id != *expected
                            || !portion.fraction.is_finite()
                            || !(0.1..=1.0).contains(&portion.fraction)
                            || portion.fraction > hybrid.cover_fractions[5] + 1e-6
                            || lake_by_cell.insert(*expected, lakes.len()).is_some()
                        {
                            return Err("candidate lake portion exceeds source water or has conflicting membership".into());
                        }
                        fractions.insert(*expected, portion.fraction);
                    }
                }
                let place = CandidatePlace {
                    id: record.id,
                    name: record.name,
                    anchor_global_id: record.anchor_global_id,
                    anchor_lonlat: record.anchor_lonlat,
                    member_global_ids: record.member_global_ids,
                    source_reference: record.source_reference,
                    geoname_id: record.geoname_id,
                    source_population_for_label_rank: record.source_population_for_label_rank,
                    member_cell_fractions: fractions,
                };
                if city {
                    cities.push(place);
                } else {
                    lakes.push(place);
                }
            }
        }
        Ok(Self {
            cities,
            lakes,
            city_by_cell,
            lake_by_cell,
        })
    }

    /// A connected urban association, independent of the label anchor lookup.
    pub fn city_for_cell(&self, global_id: u32) -> Option<&CandidatePlace> {
        self.city_by_cell
            .get(&global_id)
            .and_then(|&i| self.cities.get(i))
    }

    /// The named source lake contributing the recorded portion of this cell.
    pub fn lake_for_cell(&self, global_id: u32) -> Option<&CandidatePlace> {
        self.lake_by_cell
            .get(&global_id)
            .and_then(|&i| self.lakes.get(i))
    }
}

/// Independent of presentation transforms: prove geographic containment using
/// the binary cell's projected centre and the grid's spherical Mercator scale.
fn validate_anchor_point(point: [f64; 2], global_id: u32, map: &ImportedMap) -> Result<(), String> {
    let [lon, lat] = point;
    if !lon.is_finite()
        || !lat.is_finite()
        || !(-180.0..=180.0).contains(&lon)
        || !(-85.0..85.0).contains(&lat)
    {
        return Err("invalid geographic place anchor".into());
    }
    let cell = map
        .cells
        .values()
        .find(|c| c.global_id == global_id)
        .and_then(|c| c.hybrid.as_ref())
        .ok_or("place anchor lacks projected cell")?;
    let grid = &map.metadata["grid"];
    let radius = grid["earth_radius_m"]
        .as_f64()
        .ok_or("missing earth radius")?
        * grid["true_scale_latitude_deg"]
            .as_f64()
            .ok_or("missing scale latitude")?
            .to_radians()
            .cos();
    let side = grid["projected_micro_side_m"]
        .as_f64()
        .ok_or("missing projected side")?;
    let x = (radius * lon.to_radians() - cell.center_x_m).abs();
    let y = (radius
        * (std::f64::consts::FRAC_PI_4 + lat.to_radians() * 0.5)
            .tan()
            .ln()
        - cell.center_y_m)
        .abs();
    let tolerance = 0.001;
    if x > 3.0_f64.sqrt() * side * 0.5 + tolerance || y + x / 3.0_f64.sqrt() > side + tolerance {
        return Err("geographic place anchor lies outside assigned hex".into());
    }
    Ok(())
}

fn connected(coordinates: &BTreeSet<MicroHexCoord>) -> bool {
    let Some(&first) = coordinates.first() else {
        return true;
    };
    let mut remaining = coordinates.clone();
    remaining.remove(&first);
    let mut pending = vec![first];
    while let Some(coord) = pending.pop() {
        if let Some(neighbors) = coord.checked_neighbours() {
            for neighbor in neighbors {
                if remaining.remove(&neighbor) {
                    pending.push(neighbor);
                }
            }
        }
    }
    remaining.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::candidate_data::CandidateSettlement;
    use serde_json::{Value, json};

    fn fixture() -> (ImportedMap, CandidateData, Value) {
        let mut map = ImportedMap::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/scenarios/northern_italy"),
        )
        .unwrap();
        let center = MicroHexCoord::new(0, 0);
        let adjacent = center.checked_neighbours().unwrap()[0];
        let other = MicroHexCoord::new(3, 3);
        let shore = MicroHexCoord::new(3, 4);
        for coord in [center, adjacent] {
            let hybrid = map.cells.get_mut(&coord).unwrap().hybrid.as_mut().unwrap();
            hybrid.urban_id = 1;
            hybrid.special_surface_id = 0;
        }
        for (coord, water) in [(other, 0.95), (shore, 0.2)] {
            map.cells
                .get_mut(&coord)
                .unwrap()
                .hybrid
                .as_mut()
                .unwrap()
                .cover_fractions[5] = water;
        }
        let id = |coord| map.cells.get(&coord).unwrap().global_id;
        let mut urban = vec![id(center), id(adjacent)];
        urban.sort_unstable();
        let mut portions = vec![
            json!({"global_id":id(other),"fraction":0.9}),
            json!({"global_id":id(shore),"fraction":0.15}),
        ];
        portions.sort_by_key(|p| p["global_id"].as_u64().unwrap());
        let lake: Vec<_> = portions.iter().map(|p| p["global_id"].clone()).collect();
        let data = CandidateData {
            cells: BTreeMap::new(),
            settlements: BTreeMap::from([(
                17,
                CandidateSettlement {
                    global_id: id(center),
                    name: "Test city".into(),
                    source: json!({"source_population_for_label_rank":50000}),
                },
            )]),
            places: None,
            urban_observations: BTreeMap::new(),
        };
        let value = json!({"schema_version":1,"cities":[{
            "id":"geonames:17","name":"Test city","anchor_global_id":id(center),
            "member_global_ids":urban,"source_reference":"https://www.geonames.org/17/",
            "geoname_id":17,"source_population_for_label_rank":50000
        }],"lakes":[{
            "id":"gshhg:test","name":"Test lake","anchor_global_id":id(other),
            "member_global_ids":lake,"source_reference":"GSHHG synthetic fixture",
            "member_cell_fractions":portions
        }]});
        (map, data, value)
    }

    #[test]
    fn cities_and_lake_portions_resolve_loaded_ids_without_changing_terrain() {
        let (map, data, value) = fixture();
        let before = map.cells.clone();
        let places = CandidatePlaces::decode(&value.to_string(), &map, &data).unwrap();
        for member in &places.cities[0].member_global_ids {
            assert_eq!(places.city_for_cell(*member).unwrap().name, "Test city");
        }
        let shore_id = map.cells[&MicroHexCoord::new(3, 4)].global_id;
        assert_eq!(
            places
                .lake_for_cell(shore_id)
                .unwrap()
                .member_cell_fractions[&shore_id],
            0.15
        );
        assert!(places.city_for_cell(0).is_none());
        assert_eq!(before, map.cells);
    }

    #[test]
    fn geographic_lake_point_is_retained_and_rejects_axis_or_cell_mismatches() {
        let (map, data, mut value) = fixture();
        let source = map.cells[&MicroHexCoord::new(3, 3)]
            .hybrid
            .as_ref()
            .unwrap();
        value["lakes"][0]["anchor_lonlat"] = json!([source.longitude, source.latitude]);
        value["lakes"][0]["anchor_policy"] = json!("lake_interior_point");
        let places = CandidatePlaces::decode(&value.to_string(), &map, &data).unwrap();
        let retained = places.lakes[0].anchor_lonlat.unwrap();
        assert!((retained[0] - source.longitude).abs() < 1e-12);
        assert!((retained[1] - source.latitude).abs() < 1e-12);
        for point in [
            [source.latitude, source.longitude],
            [source.longitude + 1.0, source.latitude],
            [source.longitude, 90.0],
        ] {
            let mut bad = value.clone();
            bad["lakes"][0]["anchor_lonlat"] = json!(point);
            assert!(CandidatePlaces::decode(&bad.to_string(), &map, &data).is_err());
        }
        value["lakes"][0]["anchor_policy"] = json!("nearest_boundary");
        assert!(CandidatePlaces::decode(&value.to_string(), &map, &data).is_err());
    }

    #[test]
    fn identity_filtering_and_alias_changes_do_not_relocate_places() {
        let (map, mut data, mut value) = fixture();
        let before = CandidatePlaces::decode(&value.to_string(), &map, &data).unwrap();
        data.settlements.get_mut(&17).unwrap().name = "An alias".into();
        value["cities"][0]["name"] = json!("An alias");
        let after = CandidatePlaces::decode(&value.to_string(), &map, &data).unwrap();
        assert_eq!(
            before.cities[0].anchor_global_id,
            after.cities[0].anchor_global_id
        );
        assert_eq!(before.cities[0].id, after.cities[0].id);
        assert_eq!(
            before.cities[0].member_global_ids,
            after.cities[0].member_global_ids
        );
        value["cities"] = json!([]);
        let filtered = CandidatePlaces::decode(&value.to_string(), &map, &data).unwrap();
        assert_eq!(filtered.lakes[0].id, before.lakes[0].id);
        assert_eq!(
            filtered.lakes[0].anchor_global_id,
            before.lakes[0].anchor_global_id
        );
        assert!(
            filtered
                .city_for_cell(before.cities[0].anchor_global_id)
                .is_none()
        );
    }

    #[test]
    fn major_city_point_label_does_not_require_an_urban_cell() {
        let (mut map, data, mut value) = fixture();
        value["cities"][0]["member_global_ids"] = json!([]);
        map.cells
            .get_mut(&MicroHexCoord::new(0, 0))
            .unwrap()
            .hybrid
            .as_mut()
            .unwrap()
            .urban_id = 0;
        let places = CandidatePlaces::decode(&value.to_string(), &map, &data).unwrap();
        assert_eq!(places.cities.len(), 1);
        assert!(
            places
                .city_for_cell(places.cities[0].anchor_global_id)
                .is_none()
        );
    }

    #[test]
    fn malformed_place_identity_membership_and_source_portions_fail_closed() {
        let (map, data, valid) = fixture();
        for mode in 0..12 {
            let mut bad = valid.clone();
            match mode {
                0 => bad["schema_version"] = json!(2),
                1 => bad["cities"][0]["anchor_global_id"] = json!(0),
                2 => bad["cities"][0]["geoname_id"] = json!(99),
                3 => bad["cities"][0]["source_population_for_label_rank"] = json!(1),
                4 => bad["cities"][0]["member_global_ids"] = json!([0]),
                5 => {
                    let id = bad["cities"][0]["member_global_ids"][0].clone();
                    bad["cities"][0]["member_global_ids"] = json!([id, id]);
                }
                6 => bad["lakes"][0]["member_cell_fractions"][0]["fraction"] = json!(1.1),
                7 => bad["lakes"][0]["member_cell_fractions"][0]["fraction"] = json!(0.05),
                8 => bad["lakes"][0]["member_cell_fractions"][0]["global_id"] = json!(0),
                9 => {
                    let lake = bad["lakes"][0].clone();
                    bad["lakes"] = json!([lake, lake]);
                }
                10 => bad["cities"][0]["source_reference"] = json!("unreviewed source"),
                _ => bad["cities"][0]["name"] = json!("different city"),
            }
            assert!(
                CandidatePlaces::decode(&bad.to_string(), &map, &data).is_err(),
                "mode {mode}"
            );
        }
    }

    #[test]
    fn city_membership_cannot_cross_unbuilt_gaps_or_absorb_another_city() {
        let (mut map, data, mut value) = fixture();
        let center = MicroHexCoord::new(0, 0);
        let other = MicroHexCoord::new(6, 6);
        let hybrid = map.cells.get_mut(&other).unwrap().hybrid.as_mut().unwrap();
        hybrid.urban_id = 1;
        hybrid.special_surface_id = 0;
        let mut ids = vec![map.cells[&center].global_id, map.cells[&other].global_id];
        ids.sort_unstable();
        value["cities"][0]["member_global_ids"] = json!(ids);
        assert!(CandidatePlaces::decode(&value.to_string(), &map, &data).is_err());
        let (map, mut data, mut value) = fixture();
        data.settlements.insert(
            18,
            CandidateSettlement {
                global_id: map.cells[&center].global_id,
                name: "Second city".into(),
                source: json!({"source_population_for_label_rank":50001}),
            },
        );
        let mut second = value["cities"][0].clone();
        second["id"] = json!("geonames:18");
        second["name"] = json!("Second city");
        second["source_reference"] = json!("https://www.geonames.org/18/");
        second["geoname_id"] = json!(18);
        second["source_population_for_label_rank"] = json!(50001);
        value["cities"].as_array_mut().unwrap().push(second);
        assert!(CandidatePlaces::decode(&value.to_string(), &map, &data).is_err());
    }
}
