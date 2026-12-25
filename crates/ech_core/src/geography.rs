//! Physical cell-centre geometry. Render transforms and path costs never enter these queries.
use crate::{MicroHexCoord as Coord, MicroHexMap, MicroHexTile};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

// Every 32 km cube indexes the actual parents touching it. A local query
// visits only intersecting cubes, including across longitude wrap or a pole.
const BLOCK_MM: i64 = 32_000_000;
const CACHE_ENTRIES: usize = 512;
const MAX_CACHED_CELLS: usize = 256;
type Query = (Coord, u32);
type Blocks = BTreeMap<i64, BTreeMap<i64, BTreeMap<i64, BTreeSet<Parent>>>>;

#[derive(Debug, Clone, Copy, Eq, PartialEq, Ord, PartialOrd)]
enum Parent {
    Synthetic(i32, i32),
    Imported(u32),
}

#[derive(Default, Debug)]
struct RangeCache(Mutex<BTreeMap<Query, Vec<Coord>>>);

impl Clone for RangeCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

#[derive(Debug, Default, Clone)]
pub(crate) struct Geography {
    // Imported cells only, in Earth-centred Cartesian millimetres plus radius.
    centres: BTreeMap<Coord, [i64; 4]>,
    members: BTreeMap<Parent, Vec<Coord>>,
    blocks: Blocks,
    cache: RangeCache,
}

// Membership and block traversal only narrow candidates. Query history,
// insertion order and the indexing strategy cannot change authoritative state.
impl PartialEq for Geography {
    fn eq(&self, other: &Self) -> bool {
        self.centres == other.centres
    }
}
impl Eq for Geography {}

impl Geography {
    pub(crate) fn insert_synthetic(&mut self, coord: Coord) {
        let parent = coord.macro_parent();
        self.index(coord, Parent::Synthetic(parent.q(), parent.r()));
    }

    fn point(&self, coord: Coord) -> [i64; 3] {
        if let Some(&[x, y, z, _]) = self.centres.get(&coord) {
            return [x, y, z];
        }
        // Each synthetic axial component times 1.5 * side is a lower bound
        // on planar separation. The exact metric below removes false positives.
        [
            i64::from(coord.q()) * 4_500_000,
            i64::from(coord.r()) * 4_500_000,
            0,
        ]
    }

    fn index(&mut self, coord: Coord, parent: Parent) {
        self.cache
            .0
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
        self.members.entry(parent).or_default().push(coord);
        let [x, y, z] = self.point(coord).map(|n| n.div_euclid(BLOCK_MM));
        self.blocks
            .entry(x)
            .or_default()
            .entry(y)
            .or_default()
            .entry(z)
            .or_default()
            .insert(parent);
    }

    fn nearby_parents(&self, origin: Coord, range_m: u32) -> BTreeSet<Parent> {
        // A chord is never longer than its arc. Include half a metre for
        // nearest-metre rounding and a margin for millimetre quantisation.
        let pad = i64::from(range_m) * 1000 + 502;
        let [xs, ys, zs] = self
            .point(origin)
            .map(|n| (n - pad).div_euclid(BLOCK_MM)..=(n + pad).div_euclid(BLOCK_MM));
        let mut parents = BTreeSet::new();
        for (_, slab) in self.blocks.range(xs) {
            for (_, row) in slab.range(ys.clone()) {
                for (_, ids) in row.range(zs.clone()) {
                    parents.extend(ids);
                }
            }
        }
        parents
    }
}

impl MicroHexMap {
    /// Called after the importer's projection, macro and grid checks.
    pub(crate) fn insert_geographic(
        &mut self,
        tile: MicroHexTile,
        parent: u32,
        longitude: f64,
        latitude: f64,
        radius_m: f64,
    ) -> Result<(), String> {
        if !(-180.0..=180.0).contains(&longitude)
            || !(-90.0..=90.0).contains(&latitude)
            || !(1.0..=1.0e9).contains(&radius_m)
        {
            return Err("invalid geographic cell centre or spherical radius".into());
        }
        let (sin_lat, cos_lat) = latitude.to_radians().sin_cos();
        let (sin_lon, cos_lon) = longitude.to_radians().sin_cos();
        let key = [cos_lat * cos_lon, cos_lat * sin_lon, sin_lat, 1.0]
            .map(|value| (value * radius_m * 1000.0).round() as i64);
        self.insert_tile(tile).map_err(|e| e.to_string())?;
        let geo = Arc::make_mut(&mut self.geography);
        geo.centres.insert(tile.coordinate(), key);
        geo.index(tile.coordinate(), Parent::Imported(parent));
        Ok(())
    }

    /// Canonical imported centre (X, Y, Z, spherical radius) in millimetres
    /// for save identity. Synthetic and absent cells have no geographic key.
    #[must_use]
    pub fn geography_key(&self, coord: Coord) -> Option<[i64; 4]> {
        self.geography.centres.get(&coord).copied()
    }

    /// Surface separation rounded to the nearest metre, or None for missing
    /// cells or incompatible coordinate systems. Elevation is deliberately ignored.
    #[must_use]
    pub fn physical_distance_m(&self, a: Coord, b: Coord) -> Option<u64> {
        if self.geography.centres.is_empty() {
            self.get(a)?;
            self.get(b)?;
            let q = i128::from(a.q()) - i128::from(b.q());
            let r = i128::from(a.r()) - i128::from(b.r());
            // Flat metric for regular 3 km-sided cells, exact even at i32 extremes.
            let squared = (27_000_000 * (q * q + q * r + r * r)) as u128;
            let floor = squared.isqrt();
            return Some((floor + u128::from(squared - floor * floor > floor)) as u64);
        }
        let [ax, ay, az, radius] = self.geography_key(a)?;
        let [bx, by, bz, other] = self.geography_key(b)?;
        if radius != other {
            return None;
        }
        // Half-angle from sum and difference stays well conditioned both
        // for short distances and nearly antipodal points.
        let norm = |v: [i64; 3]| {
            v.into_iter()
                .map(|n| (n as f64).powi(2))
                .sum::<f64>()
                .sqrt()
        };
        let chord = norm([ax - bx, ay - by, az - bz]);
        let sum = norm([ax + bx, ay + by, az + bz]);
        Some((radius as f64 * chord.atan2(sum) / 500.0).round() as u64)
    }

    /// Sorted present cells at or inside the inclusive physical range, including
    /// the origin and impassable cells. The bounded cache is shared across map clones.
    #[must_use]
    pub fn cells_within_metres(&self, origin: Coord, range_m: u32) -> Vec<Coord> {
        if self.get(origin).is_none() {
            return Vec::new();
        }
        let geo = &self.geography;
        let key = (origin, range_m);
        let cache = || geo.cache.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cells) = cache().get(&key) {
            return cells.clone();
        }
        let mut cells = Vec::new();
        for parent in geo.nearby_parents(origin, range_m) {
            if let Some(members) = geo.members.get(&parent) {
                cells.extend(members.iter().copied().filter(|&dest| {
                    self.physical_distance_m(origin, dest)
                        .is_some_and(|d| d <= u64::from(range_m))
                }));
            }
        }
        cells.sort_unstable();
        if cells.len() <= MAX_CACHED_CELLS {
            let mut entries = cache();
            if entries.len() >= CACHE_ENTRIES {
                entries.pop_first();
            }
            entries.insert(key, cells.clone());
        }
        cells
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Elevation, TerrainClass, imported_map::ImportedMap};
    use std::path::Path;

    fn tile(q: i32, r: i32) -> MicroHexTile {
        MicroHexTile::new(
            Coord::new(q, r),
            TerrainClass::Plains,
            Elevation::new(0),
            q != 1,
        )
    }

    fn exhaustive(map: &MicroHexMap, origin: Coord, metres: u32) -> Vec<Coord> {
        map.iter()
            .map(|t| t.coordinate())
            .filter(|&c| {
                map.physical_distance_m(origin, c)
                    .is_some_and(|d| d <= u64::from(metres))
            })
            .collect()
    }

    #[test]
    fn synthetic_geometry_is_metric_and_cache_is_disposable() {
        let mut map = MicroHexMap::new();
        for (q, r) in [
            (0, 0),
            (-2, 1),
            (0, 2),
            (1, 0),
            (i32::MAX, 0),
            (i32::MIN, 0),
        ] {
            map.insert(tile(q, r)).unwrap();
        }
        let origin = Coord::new(0, 0);
        let absent = Coord::new(1, 1);
        assert_eq!(map.physical_distance_m(origin, absent), None);
        assert!(map.cells_within_metres(absent, u32::MAX).is_empty());
        // Both destinations take two hops but lie at different physical radii.
        assert_eq!(
            map.physical_distance_m(origin, Coord::new(-2, 1)),
            Some(9000)
        );
        assert_eq!(
            map.physical_distance_m(origin, Coord::new(0, 2)),
            Some(10392)
        );
        assert_eq!(map.cells_within_metres(origin, 5195), [origin]);
        assert_eq!(
            map.cells_within_metres(origin, 5196),
            [origin, Coord::new(1, 0)]
        );
        assert!(
            map.physical_distance_m(Coord::new(i32::MIN, 0), Coord::new(i32::MAX, 0))
                .unwrap()
                > u64::from(u32::MAX)
        );
        for range in [0, 5196, 9000, u32::MAX] {
            assert_eq!(
                map.cells_within_metres(origin, range),
                exhaustive(&map, origin, range)
            );
        }
        let old = map.clone();
        map.insert(tile(-1, 0)).unwrap();
        assert_eq!(old.cells_within_metres(origin, 5196).len(), 2);
        assert_eq!(map.cells_within_metres(origin, 5196).len(), 3);
        let mut reverse = MicroHexMap::new();
        for cell in map.iter().rev() {
            reverse.insert(*cell).unwrap();
        }
        assert_eq!(map, reverse);
        for range in 0..=CACHE_ENTRIES as u32 {
            assert_eq!(reverse.cells_within_metres(origin, range), [origin]);
        }
        assert_eq!(
            reverse.geography.cache.0.lock().unwrap().len(),
            CACHE_ENTRIES
        );
        assert_eq!(map, reverse);
    }

    #[test]
    fn geographic_distance_handles_seams_poles_antipodes_and_invalid_inputs() {
        let mut map = MicroHexMap::new();
        const RADIUS: f64 = 6_371_008.8;
        for (lon, lat, radius) in [
            (181., 0., RADIUS),
            (0., -91., RADIUS),
            (f64::NAN, 0., RADIUS),
            (0., 0., 0.),
            (0., 0., f64::INFINITY),
        ] {
            assert!(
                map.insert_geographic(tile(0, 0), 0, lon, lat, radius)
                    .is_err()
            );
        }
        assert!(map.is_empty());
        for (q, lon, lat) in [
            (0, 179.95, 0.),
            (4951, -179.95, 0.),
            (2, -0.05, 0.),
            (3, 0., 90.),
            (4, 120., 90.),
        ] {
            map.insert_geographic(tile(q, 0), q as u32, lon, lat, RADIUS)
                .unwrap();
        }
        let origin = Coord::new(0, 0);
        let other = Coord::new(4951, 0);
        assert_eq!(map.physical_distance_m(origin, other), Some(11120));
        assert_eq!(map.physical_distance_m(other, origin), Some(11120));
        assert_eq!(map.cells_within_metres(origin, 11119), [origin]);
        assert_eq!(map.cells_within_metres(origin, 11120), [origin, other]);
        assert_eq!(
            map.physical_distance_m(origin, Coord::new(2, 0)),
            Some(20_015_114)
        );
        assert_eq!(
            map.physical_distance_m(Coord::new(3, 0), Coord::new(4, 0)),
            Some(0)
        );
    }

    fn check_italy(data: ImportedMap) {
        let geo = &data.map.geography;
        assert_eq!(geo.members.len(), 16);
        for (&id, members) in &data.macros {
            assert_eq!(geo.members.get(&Parent::Imported(id)), Some(members));
        }
        let at = |row| {
            data.cells
                .iter()
                .filter_map(|(&c, cell)| (cell.hybrid.as_ref()?.row == row).then_some(c))
                .take(2)
                .collect::<Vec<_>>()
        };
        for (row, expected) in [(1920, 5800), (1945, 5689), (1970, 5578)] {
            let cells = at(row);
            let &[a, b] = cells.as_slice() else {
                panic!("missing row {row}")
            };
            assert_eq!(a.distance_to(b), 1);
            assert_eq!(data.map.physical_distance_m(a, b), Some(expected));
            assert!(geo.nearby_parents(a, 11000).len() < data.macros.len());
            for range in [
                0,
                expected as u32 - 1,
                expected as u32,
                11_000,
                15_000,
                18_000,
                23_000,
            ] {
                assert_eq!(
                    data.map.cells_within_metres(a, range),
                    exhaustive(&data.map, a, range)
                );
            }
        }
    }

    #[test]
    fn actual_map_respects_latitude_and_loaded_clipped_parents() {
        check_italy(
            ImportedMap::load(
                &Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../assets/scenarios/northern_italy"),
            )
            .unwrap(),
        );
    }

    #[test]
    #[ignore = "requires the Northern Italy V3 package"]
    fn free_play_geometry_matches_registered_grid() {
        let dir = std::env::var_os("ECH_V3_ASSET_DIR").map_or_else(
            || {
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../map-generation/output/northern-italy-v3")
            },
            std::path::PathBuf::from,
        );
        let data = ImportedMap::load(&dir).unwrap();
        assert_eq!(data.metadata["candidate"]["scenario_version"], 3);
        check_italy(data);
    }
}
