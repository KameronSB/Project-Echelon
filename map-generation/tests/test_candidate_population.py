"""Count allocation fixtures, independent of production GIS evidence."""
from contextlib import contextmanager
import math
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch
import zipfile

import numpy as np
from rasterio.io import MemoryFile
from rasterio.transform import from_origin
import shapely

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ech_mapgen import candidate_population as population

TEST_TEMP = Path(__file__).resolve().parents[1]


@contextmanager
def raster(values=((10., 0., -200.), (20., 30., 40.))):
    values = np.asarray(values, dtype=np.float32)
    with MemoryFile() as memory:
        with memory.open(driver="GTiff", width=values.shape[1], height=values.shape[0],
                         count=1, dtype="float32", nodata=-200., crs="ESRI:54009",
                         transform=from_origin(0, values.shape[0], 1, 1)) as dataset:
            dataset.write(values, 1)
            yield dataset


class AllocationTests(unittest.TestCase):
    def test_count_units_zero_and_nodata_remain_distinct(self):
        with raster() as dataset:
            count, valid, area = population.allocate(dataset, shapely.box(0, 0, 3, 2))
            self.assertEqual((count, valid, area), (100., 5., 6.))
            self.assertEqual(population.allocate(dataset, shapely.box(1, 1, 2, 2)), (0., 1., 1.))
            self.assertEqual(population.allocate(dataset, shapely.box(2, 1, 3, 2)), (0., 0., 1.))

    def test_partial_pixels_use_overlap_without_missing_area_renormalisation(self):
        with raster() as dataset:
            count, valid, area = population.allocate(dataset, shapely.box(.5, 0, 2.5, 2))
            self.assertEqual((count, valid, area), (65., 3.5, 4.))

    def test_outside_and_empty_footprints_have_unknown_coverage(self):
        with raster() as dataset:
            self.assertEqual(population.allocate(dataset, shapely.box(10, 10, 11, 11)), (0., 0., 1.))
            self.assertEqual(population.allocate(dataset, shapely.GeometryCollection()), (0., 0., 0.))

    def test_negative_valid_count_is_rejected_nan_is_unobserved(self):
        with raster(((-1., 1.),)) as dataset:
            with self.assertRaisesRegex(ValueError, "Negative"):
                population.allocate(dataset, shapely.box(0, 0, 2, 1))
        with raster(((float("nan"), 1.),)) as dataset:
            self.assertEqual(population.allocate(dataset, shapely.box(0, 0, 2, 1)), (1., 1., 2.))

    def test_disjoint_country_portions_and_unassigned_remainder_conserve(self):
        domain = shapely.box(.5, 0, 2.5, 2)
        portions = [domain.intersection(shapely.box(0, 0, 1.1, 2)),
                    domain.intersection(shapely.box(1.3, 0, 3, 2))]
        portions.append(domain.difference(shapely.union_all(portions)))
        with raster() as dataset:
            whole = population.allocate(dataset, domain)[0]
            self.assertAlmostEqual(math.fsum(population.allocate(dataset, p)[0] for p in portions), whole)
            self.assertGreater(population.allocate(dataset, portions[-1])[0], 0)

    def test_regional_chunks_match_independent_union(self):
        regions = [shapely.box(0, 0, 1.25, 2), shapely.box(1.25, 0, 3, 2)]
        with raster() as dataset:
            pieces = [population.allocate(dataset, p)[0] for p in regions]
            whole = population.allocate(dataset, shapely.union_all(regions))[0]
            self.assertEqual(math.fsum(pieces), whole)


class ScalingTests(unittest.TestCase):
    def target(self):
        return dict(country="AAA", year=1935, population=40., source_reference="synthetic fixture",
                    territory_id="synthetic-full-A", mask_sha256="1"*64, modern_epoch=2020)

    def denominator(self):
        target = self.target()
        return dict(territory_id=target["territory_id"], mask_sha256=target["mask_sha256"],
                    modern_epoch=2020, population=100., scope="full_matching_territory",
                    method=population.METHOD, source_sha256="2"*64, valid_fraction=1.)

    def test_empty_reviewed_target_table_is_unavailable(self):
        self.assertEqual(population.historical_factors([], {}), {})

    def test_scaling_applies_country_factors_to_cross_border_contributions(self):
        factor = population.historical_factors([self.target()], {"AAA": self.denominator()})
        factor["BBB"] = .8
        contributions = {9: {"AAA": 10., "BBB": 20.}, 2: {"AAA": 5.}}
        scaled = population.scale_contributions(contributions, factor)
        self.assertEqual(scaled, {2: 2., 9: 20.})
        self.assertEqual(contributions[9]["BBB"], 20.)

    def test_crop_territory_epoch_and_method_mismatch_fail(self):
        for field, bad in (("scope", "candidate_crop"), ("territory_id", "modern-border-assumption"),
                           ("mask_sha256", "3"*64), ("modern_epoch", 2021), ("method", "density-proxy")):
            denominator = self.denominator()
            denominator[field] = bad
            with self.subTest(field=field), self.assertRaises(ValueError):
                population.historical_factors([self.target()], {"AAA": denominator})

    def test_nonfinite_targets_or_denominators_are_rejected(self):
        for bad in (float("nan"), float("inf"), -1., 0.):
            target = self.target()
            target["population"] = bad
            with self.subTest(target=bad), self.assertRaises(ValueError):
                population.historical_factors([target], {"AAA": self.denominator()})
            total = self.denominator()
            total["population"] = bad
            with self.subTest(total=bad), self.assertRaises(ValueError):
                population.historical_factors([self.target()], {"AAA": total})

    def test_historical_denominator_requires_complete_coverage(self):
        for coverage in (.5, 0., float("nan"), float("inf"), None, True, 1.0000001):
            total = self.denominator()
            total["valid_fraction"] = coverage
            with self.subTest(coverage=coverage), self.assertRaisesRegex(ValueError, "coverage"):
                population.historical_factors([self.target()], {"AAA": total})

    def test_historical_denominator_requires_source_and_mask_checksums(self):
        for missing in ("source_sha256", "mask_sha256", "valid_fraction"):
            total = self.denominator()
            del total[missing]
            with self.subTest(missing=missing), self.assertRaisesRegex(ValueError, "provenance"):
                population.historical_factors([self.target()], {"AAA": total})
        for checksum in (None, "", "a"*63, "g"*64):
            total = self.denominator()
            total["source_sha256"] = checksum
            with self.subTest(source_checksum=checksum), self.assertRaisesRegex(ValueError, "checksum"):
                population.historical_factors([self.target()], {"AAA": total})
            target = self.target()
            total = self.denominator()
            target["mask_sha256"] = total["mask_sha256"] = checksum
            with self.subTest(mask_checksum=checksum), self.assertRaises(ValueError):
                population.historical_factors([target], {"AAA": total})

    def test_missing_country_does_not_become_zero(self):
        with self.assertRaises((KeyError, ValueError)):
            population.scale_contributions({1: {"MISSING": 30.}}, {"AAA": .4})

    def test_global_largest_remainder_stable_across_chunk_merge_and_order(self):
        complete = {4: .5, 2: .5, 9: .3, 1: 1.2}
        rounded = population.rounded_counts(complete)
        self.assertEqual(sum(rounded.values()), 3)
        self.assertEqual(rounded[2], 1)
        self.assertEqual(rounded[4], 1)
        self.assertEqual(rounded, population.rounded_counts(dict(reversed(list(complete.items())))))
        merged = dict({4: .5, 9: .3}, **{})
        merged.update({2: .5, 1: 1.2})
        self.assertEqual(rounded, population.rounded_counts(merged))

    def test_full_country_denominator_rejects_missing_coverage(self):
        with raster() as dataset, tempfile.TemporaryDirectory(dir=TEST_TEMP) as directory:
            with self.assertRaises(ValueError):
                population.full_country_total(dataset, shapely.box(0, 0, 3, 2), "a"*64, "b"*64,
                                              "synthetic-mask", directory, lambda: None)

    def test_full_country_cache_source_mask_and_method_identity(self):
        with raster(((10., 20.), (30., 40.))) as dataset, tempfile.TemporaryDirectory(dir=TEST_TEMP) as directory:
            territory = shapely.box(0, 0, 2, 2)
            first = population.full_country_total(dataset, territory, "a"*64, "b"*64,
                                                  "synthetic-mask", directory, lambda: None)
            repeated = population.full_country_total(dataset, territory, "a"*64, "b"*64,
                                                     "synthetic-mask", directory, lambda: None)
            self.assertEqual(first, repeated)
            self.assertEqual(first["population"], 100.)
            self.assertEqual(first["scope"], "full_matching_territory")
            other = population.full_country_total(dataset, territory, "c"*64, "b"*64,
                                                   "synthetic-mask", directory, lambda: None)
            self.assertNotEqual(first["source_sha256"], other["source_sha256"])
            self.assertEqual(len(list(Path(directory).glob("country-total-*.json"))), 2)

    def test_full_country_row_chunks_conserve_partial_border_pixels(self):
        with raster(np.ones((259, 2))) as dataset, tempfile.TemporaryDirectory(dir=TEST_TEMP) as directory:
            territory = shapely.box(.25, .5, 1.75, 258.5)
            total = population.full_country_total(dataset, territory, "a"*64, "b"*64,
                                                  "synthetic-mask", directory, lambda: None)
            self.assertAlmostEqual(total["population"], 387.)
            self.assertAlmostEqual(total["population"], population.allocate(dataset, territory)[0])

    def test_country_cache_rejects_invalid_hashes_on_creation_and_read(self):
        with raster(((10., 20.), (30., 40.))) as dataset, tempfile.TemporaryDirectory(dir=TEST_TEMP) as directory:
            territory = shapely.box(0, 0, 2, 2)
            for source, mask in (("placeholder", "b"*64), ("a"*64, "g"*64)):
                with self.assertRaisesRegex(ValueError, "identity"):
                    population.full_country_total(dataset, territory, source, mask,
                                                  "synthetic-mask", directory, lambda: None)
            self.assertFalse(list(Path(directory).iterdir()))
            population.full_country_total(dataset, territory, "a"*64, "b"*64,
                                          "synthetic-mask", directory, lambda: None)
            path = next(Path(directory).glob("country-total-*.json"))
            import json
            corrupt = json.loads(path.read_text())
            corrupt["source_sha256"] = "placeholder"
            path.write_text(json.dumps(corrupt))
            with self.assertRaisesRegex(ValueError, "identity"):
                population.full_country_total(dataset, territory, "a"*64, "b"*64,
                                              "synthetic-mask", directory, lambda: None)

    def test_interrupted_country_total_never_publishes_partial_denominator(self):
        def interrupt():
            raise KeyboardInterrupt()
        with raster(((10., 20.), (30., 40.))) as dataset, tempfile.TemporaryDirectory(dir=TEST_TEMP) as directory:
            with self.assertRaises(KeyboardInterrupt):
                population.full_country_total(dataset, shapely.box(0, 0, 2, 2), "a"*64, "b"*64,
                                              "synthetic-mask", directory, interrupt)
            self.assertFalse(list(Path(directory).glob("country-total-*.json")))


class SettlementTests(unittest.TestCase):
    @staticmethod
    def record(gid, name, longitude, latitude, population_count):
        fields = [str(gid), name, name + " ASCII", "Alias,Zed,Alias", str(latitude), str(longitude),
                  "P", "PPL", "IT", "", "", "", "", "", str(population_count), "", "", "Europe/Rome", "2020-01-01"]
        return "\t".join(fields) + "\n"

    def test_stable_boundary_assignment_multiple_names_and_label_only_counts(self):
        class Identity:
            def transform(self, x, y):
                return x, y
        cells = [dict(global_id=20), dict(global_id=10)]
        polygons = [shapely.box(0, 0, 1, 1), shapely.box(1, 0, 2, 1)]
        with tempfile.TemporaryDirectory(dir=TEST_TEMP) as directory:
            archive = Path(directory) / "cities.zip"
            with zipfile.ZipFile(archive, "w") as output:
                output.writestr("cities500.txt", self.record(1, "On edge", 1, .5, 900000) +
                                self.record(2, "Second", 1.5, .5, 300) +
                                self.record(3, "Outside", 10, 10, 999999))
            with patch.object(population, "polygons_in", return_value=polygons), \
                 patch.object(population, "grid_crs", return_value="EPSG:4326"), \
                 patch.object(population.Transformer, "from_crs", return_value=Identity()), \
                 patch.object(population, "source_path", return_value=archive):
                result = population.assign_settlements(cells, {}, Path(directory), {})
            self.assertEqual([p["global_id"] for p in result], [10, 10])
            self.assertEqual([p["geoname_id"] for p in result], [1, 2])
            self.assertEqual(result[0]["alternate_names"], ["Alias", "Zed"])
            self.assertEqual(result[0]["source_population_for_label_rank"], 900000)
            self.assertNotIn("population_2020", result[0])


if __name__ == "__main__":
    unittest.main()
