"""Small fixtures for named urban associations and actual lake portions."""

from copy import deepcopy
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

import shapely
from shapely.geometry import Point, box, mapping, shape

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ech_mapgen import candidate_places as places


def cell(gid, q, r=0, urban=1, special=0):
    return dict(global_id=gid, col=q + r // 2, row=r, urban_id=urban,
                special_surface_id=special)


def settlement(pid, gid, population=100000, name=None, feature="PPL"):
    return dict(geoname_id=pid, global_id=gid, name=name or f"City {pid}",
                source_population_for_label_rank=population, feature_code=feature)


CITY_POLICY = dict(city_minimum_source_population=50000,
                   city_maximum_projected_distance_m=20000)


class CityAssociationTests(unittest.TestCase):
    def associate(self, cells, settlements, radius=20000):
        centers = {c["global_id"]: ((c["col"] - c["row"] // 2) * 5000., c["row"] * 5000.)
                   for c in cells}
        return places.associate_cities(cells, settlements, centers,
            dict(CITY_POLICY, city_maximum_projected_distance_m=radius))

    def test_large_city_grows_only_through_observed_urban_neighbours(self):
        cells = [cell(1, -2), cell(2, -1), cell(3, 0), cell(4, 1, urban=0), cell(5, 2)]
        records, report = self.associate(cells, [settlement(70, 2)])
        self.assertEqual(records[0]["member_global_ids"], [1, 2, 3])
        self.assertEqual(report["unassociated_urban_cells"], [5])
        self.assertEqual(cells[3]["urban_id"], 0)

    def test_major_point_label_does_not_force_rural_cell_urban(self):
        records, report = self.associate([cell(1, 0, urban=0), cell(2, 1)], [settlement(70, 1)])
        self.assertEqual(records[0]["anchor_global_id"], 1)
        self.assertEqual(records[0]["member_global_ids"], [])
        self.assertEqual(report["point_only_cities"], ["geonames:70"])

    def test_coastal_city_label_does_not_expand_through_special_water(self):
        records, _ = self.associate([cell(1, 0, special=1), cell(2, 1)], [settlement(70, 1)])
        self.assertEqual(records[0]["member_global_ids"], [])

    def test_competing_centres_keep_distinct_connected_urban_areas(self):
        cells = [cell(q + 1, q) for q in range(5)]
        records, _ = self.associate(cells, [settlement(70, 1), settlement(80, 5, 200000)])
        self.assertEqual(records[0]["member_global_ids"], [1, 2])
        self.assertEqual(records[1]["member_global_ids"], [3, 4, 5])

    def test_equal_distance_population_tie_uses_stable_geonames_id(self):
        records, _ = self.associate([cell(q + 1, q) for q in range(3)],
                                   [settlement(80, 1), settlement(70, 3)])
        self.assertEqual(records[0]["member_global_ids"], [2, 3])
        self.assertEqual(records[1]["member_global_ids"], [1])

    def test_radius_limits_large_contiguous_urban_corridor(self):
        records, _ = self.associate([cell(q + 1, q) for q in range(8)], [settlement(70, 1)], 10000)
        self.assertEqual(records[0]["member_global_ids"], [1, 2, 3])

    def test_multiple_city_points_in_same_cell_do_not_duplicate_membership(self):
        records, _ = self.associate([cell(1, 0), cell(2, 1)],
                                   [settlement(70, 1), settlement(80, 1, 200000)])
        self.assertEqual(records[0]["member_global_ids"], [])
        self.assertEqual(records[1]["member_global_ids"], [1, 2])

    def test_neighbourhood_points_and_small_places_do_not_become_major_city_labels(self):
        records, _ = self.associate([cell(1, 0)],
            [settlement(70, 1, 49999), settlement(71, 1, 50000), settlement(72, 1, 500000, feature="PPLX")])
        self.assertEqual([r["geoname_id"] for r in records], [71])

    def test_input_order_does_not_change_output_or_mutate_population(self):
        cells = [cell(q + 1, q) for q in range(5)]
        settlements = [settlement(70, 1), settlement(80, 5)]
        original = deepcopy((cells, settlements))
        one = self.associate(cells, settlements)
        two = self.associate(cells[::-1], settlements[::-1])
        self.assertEqual(one, two)
        self.assertEqual((cells, settlements), original)

    def test_partial_boundary_and_negative_coordinates_do_not_invent_neighbours(self):
        records, _ = self.associate([cell(99, -20, -8), cell(100, -19, -8)], [settlement(70, 99)])
        self.assertEqual(records[0]["member_global_ids"], [99, 100])

    def test_malformed_anchors_duplicate_ids_and_invalid_policy_fail(self):
        with self.assertRaisesRegex(ValueError, "outside"):
            self.associate([cell(1, 0)], [settlement(70, 2)])
        with self.assertRaisesRegex(ValueError, "Duplicate GeoNames"):
            self.associate([cell(1, 0)], [settlement(70, 1), settlement(70, 1)])
        with self.assertRaisesRegex(ValueError, "Duplicate cell"):
            self.associate([cell(1, 0), cell(1, 1)], [])
        with self.assertRaisesRegex(ValueError, "distance"):
            self.associate([cell(1, 0)], [], float("nan"))

    def test_threshold_only_update_reuses_lake_observations_without_source_reads(self):
        cells = [cell(1, 0, urban=0)]
        saved = ([dict(id="lake:1", member_global_ids=[1])], dict(named_lakes=1))
        config = dict(places=CITY_POLICY, _cached_lake_result=saved)
        with patch.object(places, "projected_polygon", return_value=box(0, 0, 1, 1)), patch.object(places, "build_lakes") as reader:
            result, report = places.build_places(cells, {}, dict(settlements=[settlement(70, 1)]), None, None, config)
        reader.assert_not_called()
        self.assertEqual(result["lakes"], saved[0])
        self.assertTrue(report["lake_cache_reused"])


def lake(identity, geometry):
    return dict(id=identity, name=identity, source_reference="https://example.test/lake", geometry=geometry)


class LakePortionTests(unittest.TestCase):
    def test_narrow_lake_label_is_inside_water_even_when_anchor_cell_center_is_land(self):
        cells = {1: box(0, 0, 1, 1)}
        water = box(.02, .1, .30, .9)
        records, _ = places.lake_portions(cells, [lake("A", water)], .1)
        record = records[0]
        # This reproduces Como/Orta/Varese: greatest water fraction does not
        # imply that the selected hex centre is in the named water polygon.
        self.assertFalse(water.covers(cells[record["anchor_global_id"]].centroid))
        anchor = record.get("anchor_area_xy", tuple(cells[record["anchor_global_id"]].centroid.coords)[0])
        self.assertTrue(water.contains(Point(anchor)))
        self.assertTrue(cells[1].contains(Point(record["anchor_area_xy"])))

    def test_lake_anchor_identity_survives_reorder_filter_alias_and_multipart_clipping(self):
        cells = {1: box(0, 0, 1, 1), 2: box(1, 0, 2, 1)}
        water = box(.05, .1, .3, .9).union(box(.7, .1, .95, .9))
        sources = [lake("B", box(1.1, .1, 1.3, .9)), lake("A", water)]
        first, _ = places.lake_portions(cells, sources, .1)
        sources.reverse()
        sources[0]["name"] = "Alias in another language"
        second, _ = places.lake_portions(dict(reversed(list(cells.items()))), sources, .1)
        filtered, _ = places.lake_portions(cells, sources[:1], .1)
        self.assertEqual([p["id"] for p in first], ["A", "B"])
        self.assertEqual(first[0]["anchor_area_xy"], second[0]["anchor_area_xy"])
        self.assertEqual(first[0]["anchor_area_xy"], filtered[0]["anchor_area_xy"])
        self.assertTrue(water.contains(Point(filtered[0]["anchor_area_xy"])))
        self.assertEqual(first[0]["member_global_ids"], [1])

    def test_shoreline_cell_retains_real_fraction_without_urban_or_water_forcing(self):
        cells = {1: box(0, 0, 1, 1), 2: box(1, 0, 2, 1), 3: box(2, 0, 3, 1)}
        records, _ = places.lake_portions(cells, [lake("L1", box(.8, 0, 2.05, 1))], .1)
        self.assertEqual(records[0]["member_global_ids"], [1, 2])
        self.assertEqual(records[0]["anchor_global_id"], 2)
        self.assertAlmostEqual(records[0]["member_cell_fractions"][0]["fraction"], .2)

    def test_island_hole_is_excluded_and_disjoint_lake_cells_allowed(self):
        cells = {1: box(0, 0, 1, 1), 2: box(1, 0, 2, 1), 3: box(2, 0, 3, 1)}
        water = box(0, 0, 3, 1).difference(box(1, 0, 2, 1))
        records, _ = places.lake_portions(cells, [lake("L1", water)], .1)
        self.assertEqual(records[0]["member_global_ids"], [1, 3])

    def test_overlapping_lakes_select_greatest_portion_then_stable_id(self):
        cells = {1: box(0, 0, 1, 1), 2: box(1, 0, 2, 1)}
        sources = [lake("B", box(.5, 0, 2, 1)), lake("A", box(0, 0, 1.5, 1))]
        records, report = places.lake_portions(cells, sources, .1)
        self.assertEqual([(r["id"], r["member_global_ids"]) for r in records], [("A", [1]), ("B", [2])])
        self.assertEqual(len(report["lake_overlap_conflicts"]), 2)
        records, _ = places.lake_portions({1: cells[1]}, [lake("B", cells[1]), lake("A", cells[1])], .1)
        self.assertEqual(records[0]["id"], "A")

    def test_polygon_touching_boundary_is_not_lake_membership(self):
        records, report = places.lake_portions({1: box(0, 0, 1, 1)}, [lake("A", box(1, 0, 2, 1))], .1)
        self.assertEqual(records, [])
        self.assertEqual(report["named_lakes_below_cell_portion_threshold"], ["A"])

    def test_repeat_order_and_split_footprint_portions_are_consistent(self):
        cells = {1: box(0, 0, 1, 1), 2: box(1, 0, 2, 1)}
        sources = [lake("A", box(.2, 0, 1.8, 1))]
        whole, _ = places.lake_portions(cells, sources, .1)
        reversed_result, _ = places.lake_portions(dict(reversed(list(cells.items()))), sources, .1)
        self.assertEqual(whole, reversed_result)
        fractions = []
        for gid, polygon in cells.items():
            chunk, _ = places.lake_portions({gid: polygon}, sources, .1)
            fractions.extend(chunk[0]["member_cell_fractions"])
        self.assertEqual(whole[0]["member_cell_fractions"], fractions)

    def test_duplicate_source_and_invalid_fraction_fail(self):
        cells = {1: box(0, 0, 1, 1)}
        with self.assertRaisesRegex(ValueError, "Duplicate lake"):
            places.lake_portions(cells, [lake("A", cells[1]), lake("A", cells[1])], .1)
        for invalid in (0, -1, float("nan"), 2):
            with self.assertRaisesRegex(ValueError, "minimum lake"):
                places.lake_portions(cells, [], invalid)


class FakeSource:
    crs = "EPSG:4326"
    schema = {"properties": {"id": "str", "parent_id": "int"}}

    def __init__(self, features):
        self.features = features

    def __enter__(self):
        return self

    def __exit__(self, *unused):
        return False

    def filter(self, bbox):
        return [feature for feature in self.features if shape(feature["geometry"]).intersects(box(*bbox))]


class SourceHierarchyTests(unittest.TestCase):
    def run_source(self, overrides):
        def feature(identity, parent, geometry):
            return dict(properties=dict(id=identity, parent_id=parent), geometry=mapping(geometry))

        levels = {2: [feature("10", "0", box(0, 0, 10, 10)), feature("20", "0", box(11, 0, 12, 1))],
                  3: [feature("30", "10", box(3, 3, 7, 7))],
                  4: [feature("40", "30", box(4, 4, 5, 5))]}
        def opened(path):
            level = int(path.rsplit("_L", 1)[1].split(".", 1)[0])
            return FakeSource(levels[level])
        with patch.object(places, "source_path", return_value=Path("fixture.zip")), patch.object(places.fiona, "open", side_effect=opened):
            return places.read_named_lakes(Path("."), {}, box(0, 0, 12, 10), dict(lake_name_overrides=overrides))

    def override(self):
        return dict(gshhg_id="10", name="Known lake", evidence_point_lonlat=[1, 1],
                    source_reference="https://example.test/reviewed-name")

    def test_names_match_exact_source_ids_islands_and_ponds_do_not_inherit_outer_name(self):
        records, report = self.run_source([self.override()])
        self.assertEqual(records[0]["id"], "gshhg:2.3.7:L2:10")
        self.assertEqual(records[0]["geometry"].area, 84)
        self.assertEqual(report["unnamed_gshhg_lake_ids"], ["20"])
        self.assertEqual(report["unnamed_gshhg_pond_ids"], ["40"])

    def test_wrong_evidence_point_unknown_identity_and_missing_evidence_fail(self):
        for changes, message in ((dict(evidence_point_lonlat=[20, 20]), "evidence point"),
                                 (dict(evidence_point_lonlat=[4, 4]), "lake island"),
                                 (dict(gshhg_id="99"), "outside"),
                                 (dict(source_reference=""), "evidence")):
            override = dict(self.override(), **changes)
            with self.assertRaisesRegex(ValueError, message):
                self.run_source([override])

    def test_duplicate_reviewed_name_identity_fails(self):
        with self.assertRaisesRegex(ValueError, "Duplicate lake name"):
            self.run_source([self.override(), self.override()])


if __name__ == "__main__":
    unittest.main()
