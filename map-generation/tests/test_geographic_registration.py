"""Independent source registration and identity tests for the V3 label audit."""
from copy import deepcopy
import io
import math
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

from pyproj import Transformer

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import audit_v3_geographic_places as audit
from ech_mapgen.candidate_grid import grid_crs, read_grid
from ech_mapgen.candidate_places import associate_cities
from ech_mapgen import candidate_population as population


class IndependentRegistrationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.grid, cls.cells, _ = read_grid(audit.ROOT / "assets/scenarios/northern_italy")

    def test_frozen_control_places_contain_correct_stable_cells(self):
        for _, (name, lon, lat, expected) in audit.CONTROLS.items():
            with self.subTest(name=name):
                point = audit.direct_project(self.grid, lon, lat)
                self.assertEqual(audit.containing_id(self.grid, self.cells, point), expected)
                pyproj_point = Transformer.from_crs("EPSG:4326", grid_crs(self.grid), always_xy=True).transform(lon, lat)
                self.assertLess(math.dist(point, pyproj_point), 1e-6)

    def test_independent_east_north_axis_checks_are_not_round_trips(self):
        grid = self.grid
        west = audit.direct_project(grid, 7.68682, 45.07049)
        east = audit.direct_project(grid, 10.21472, 45.53558)
        north = audit.direct_project(grid, 7.68682, 46.07049)
        self.assertGreater(east[0], west[0])
        self.assertGreater(north[1], west[1])
        self.assertEqual(north[0], west[0])
        # Analytic magnitudes catch metres/km and full-origin/recentering errors.
        self.assertAlmostEqual(west[0], 549414.0745826713, places=6)
        self.assertGreater(west[1], 3_600_000)
        self.assertLess(west[1], 3_700_000)

    def test_loaded_cell_centres_match_direct_global_lattice(self):
        for cell in self.cells:
            center = audit.analytic_center(self.grid, cell["row"], cell["col"])
            self.assertLess(math.dist(center, (cell["center_x_m"], cell["center_y_m"])), 1e-6)
            self.assertLess(math.dist(center, audit.direct_project(self.grid, cell["longitude"], cell["latitude"])), 1e-6)

    def test_known_city_order_survives_loaded_local_coordinate_mapping(self):
        by_id = {c["global_id"]: c for c in self.cells}
        coordinates = {}
        for _, (name, _, _, gid) in audit.CONTROLS.items():
            cell = by_id[gid]
            q, r = audit.local_coordinate(cell["row"], cell["col"])
            coordinates[name] = (q, r)
            # Geographic east is -Z before the shared presentation repair;
            # this documents authority, not a screen-orientation expectation.
        self.assertEqual(coordinates["Turin"], (2, 22))
        self.assertEqual(coordinates["Milan"], (10, -3))
        self.assertEqual(coordinates["Bergamo"], (15, -12))
        self.assertEqual(coordinates["Brescia"], (12, -18))


class IdentityTransformer:
    @staticmethod
    def transform(x, y):
        return x, y


class FixtureArchive:
    def __init__(self, rows):
        self.rows = rows

    def __enter__(self):
        return self

    def __exit__(self, *unused):
        return False

    def open(self, name):
        if name != "cities500.txt":
            raise AssertionError(name)
        return io.BytesIO("".join(self.rows).encode("utf-8"))


def row(identity, x, y, name="Settlement", feature_class="P"):
    fields = [str(identity), name, name, "Alias A,Alias B", str(y), str(x), feature_class,
              "PPL", "IT", "", "", "", "", "", "100000", "0", "0", "Europe/Rome", "2026-01-01"]
    return "\t".join(fields) + "\n"


class AssignmentBoundaryTests(unittest.TestCase):
    grid = dict(projected_micro_side_m=2.0, origin_x_m=0.0, origin_y_m=0.0,
                earth_radius_m=6371008.8, true_scale_latitude_deg=50)

    def assign(self, cells, rows):
        # Identity CRS isolates production containment/tie/crop logic. Real CRS
        # order and numeric registration are checked independently above.
        with patch.object(population, "source_path", return_value=Path("fixture.zip")), \
             patch.object(population.zipfile, "ZipFile", return_value=FixtureArchive(rows)), \
             patch.object(population.Transformer, "from_crs", return_value=IdentityTransformer()):
            return population.assign_settlements(cells, self.grid, Path("."), {})

    def test_negative_coordinates_and_boundary_tie_are_stable_under_reorder(self):
        cells = [dict(global_id=8, row=-2, col=-2), dict(global_id=3, row=-2, col=-1)]
        x, y = audit.analytic_center(self.grid, -2, -2)
        records = [row(80, x, y), row(30, x + math.sqrt(3), y)]
        one = self.assign(cells, records)
        two = self.assign(cells[::-1], records[::-1])
        self.assertEqual(one, two)
        self.assertEqual([(r["geoname_id"], r["global_id"]) for r in one], [(30, 3), (80, 8)])
        self.assertEqual(audit.containing_id(self.grid, cells, (x + math.sqrt(3), y)), 3)

    def test_outside_footprint_does_not_snap_to_nearest_boundary(self):
        cells = [dict(global_id=8, row=-2, col=-2)]
        x, y = audit.analytic_center(self.grid, -2, -2)
        records = self.assign(cells, [row(8, x, y), row(9, x + 2, y), row(10, x + 100, y)])
        self.assertEqual([r["geoname_id"] for r in records], [8])

    def test_administrative_record_with_same_name_is_not_a_city(self):
        cells = [dict(global_id=8, row=-2, col=-2)]
        x, y = audit.analytic_center(self.grid, -2, -2)
        records = self.assign(cells, [row(8, x, y), row(9, x, y, feature_class="A")])
        self.assertEqual([r["geoname_id"] for r in records], [8])

    def test_alias_name_and_urban_change_cannot_relocate_anchor(self):
        cells = [dict(global_id=8, row=-2, col=-2, urban_id=1, special_surface_id=0)]
        center = audit.analytic_center(self.grid, -2, -2)
        source = self.assign(cells, [row(8, *center)])
        policy = dict(city_minimum_source_population=50000, city_maximum_projected_distance_m=20000)
        first, _ = associate_cities(cells, source, {8: center}, policy)
        renamed = deepcopy(source)
        renamed[0].update(name="Another language", alternate_names=["Different alias"])
        cells[0]["urban_id"] = 0
        second, _ = associate_cities(cells, renamed, {8: center}, policy)
        self.assertEqual(first[0]["id"], second[0]["id"])
        self.assertEqual(first[0]["anchor_global_id"], second[0]["anchor_global_id"])
        self.assertEqual(first[0]["member_global_ids"], [8])
        self.assertEqual(second[0]["member_global_ids"], [])


if __name__ == "__main__":
    unittest.main()
