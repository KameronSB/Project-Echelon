"""Small deterministic topology fixtures; production measurements are separate."""
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest

from shapely.geometry import LineString

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ech_mapgen.candidate_rivers import (
    OFFSETS, SharedGraph, _chain_line, _downstream, _po_seed, _published_runs,
    _regional_sources, _validate_fit, canonical, corner_id, edge_id, river_grid,
)


def fixture():
    header = dict(projected_micro_side_m=1., columns=100, rows=100,
                  earth_radius_m=6371008.8, true_scale_latitude_deg=50.,
                  minimum_latitude_deg=-58., maximum_latitude_deg=72.,
                  origin_x_m=-100., origin_y_m=-100.)
    cells = [dict(global_id=r * 100 + c, row=r, col=c)
             for r in range(12, 17) for c in range(12, 17)]
    return cells, river_grid(header)


class SharedRiverGraphTests(unittest.TestCase):
    def setUp(self):
        self.cells, self.grid = fixture()
        self.graph = SharedGraph(self.cells, self.grid, 3)

    def line(self, a, b):
        return LineString([self.graph.positions[a], self.graph.positions[b]])

    def test_shared_sides_reciprocal_identity_including_negative_projected_positions(self):
        for edge, cells in self.graph.incidences.items():
            self.assertEqual(len(cells), 2)
            self.assertEqual((cells[0]["side"] + 3) % 6, cells[1]["side"])
            self.assertEqual(edge_id(edge), edge_id(tuple(reversed(edge))))
            for cell in cells:
                row, col = divmod(cell["global_hex_id"], 100)
                endpoints = [(2 * col + (row & 1) + OFFSETS[i][0], 3 * row + OFFSETS[i][1])
                             for i in (cell["side"], (cell["side"] + 1) % 6)]
                self.assertEqual(tuple(sorted(endpoints)), edge)
        self.assertLess(max(x for x, _ in self.graph.positions.values()), 0)

    def test_continuous_route_is_deterministic_under_cell_permutation(self):
        a, b = (25, 37), (33, 49)
        first = self.graph.route(self.line(a, b), a, b, 2.)
        other = SharedGraph(list(reversed(self.cells)), self.grid, 3)
        self.assertEqual(first, other.route(self.line(a, b), a, b, 2.))
        self.assertEqual(len(first), len(set(first)))
        for x, y in zip(first, first[1:]):
            self.assertIn(y, self.graph.adjacency[x])

    def test_full_edge_displacement_and_reverse_source_bound(self):
        a, b = (25, 37), (33, 49)
        line = self.line(a, b).segmentize(.1)
        path = self.graph.route(line, a, b, 2.)
        quality = _validate_fit(line, self.graph, path, 2.)
        self.assertLessEqual(quality["source_to_fit_bound_projected_m"], 2.)
        with self.assertRaisesRegex(ValueError, "displacement"):
            self.graph.route(line, a, b, .01)

    def test_parallel_channels_do_not_share_sides_or_unproven_junctions(self):
        a, b = (25, 37), (25, 49)
        first = self.graph.route(self.line(a, b), a, b, 1.5)
        c, d = (29, 37), (29, 49)
        second = self.graph.route(self.line(c, d), c, d, 1.5, first,
                                  {tuple(sorted(e)) for e in zip(first, first[1:])})
        self.assertFalse(set(first).intersection(second))

    def test_tributary_meets_only_explicit_receiving_vertex(self):
        a, b = (25, 37), (25, 49)
        receiving = self.graph.route(self.line(a, b), a, b, 1.5)
        join = receiving[len(receiving) // 2]
        start = (33, 43)
        path = self.graph.route(self.line(start, join), start, join, 2.,
                                set(receiving) - {join},
                                {tuple(sorted(e)) for e in zip(receiving, receiving[1:])})
        self.assertEqual(set(path).intersection(receiving), {join})

    def test_crop_publication_keeps_continuity_without_inventing_outlets(self):
        a, b = (19, 31), (37, 55)
        path = self.graph.route(self.line(a, b), a, b, 2.)
        runs = _published_runs(self.graph, path)
        self.assertTrue(runs)
        self.assertLess(sum(len(r)-1 for r in runs), len(path)-1)
        for run in runs:
            for x, y in zip(run, run[1:]):
                self.assertTrue(any(c["active"] for c in self.graph.incidences[tuple(sorted((x, y)))]))
        # Halo still contains the omitted upstream/downstream edges.
        self.assertTrue(all(tuple(sorted(pair)) in self.graph.incidences for pair in zip(path, path[1:])))

    def test_collapsed_endpoint_and_blocked_graph_fail_closed(self):
        a, b = (25, 37), (33, 49)
        with self.assertRaisesRegex(ValueError, "collapse"):
            self.graph.route(self.line(a, b), a, a, 2.)
        with self.assertRaisesRegex(ValueError, "no connected"):
            self.graph.route(self.line(a, b), a, b, 2., forbidden_edges=self.graph.incidences)


class SourceTopologyTests(unittest.TestCase):
    @staticmethod
    def reaches():
        return {1: dict(properties={"NEXT_DOWN": 2}, line=LineString([(0, 0), (1, 0)])),
                2: dict(properties={"NEXT_DOWN": 0}, line=LineString([(1, 0), (2, 0)])),
                3: dict(properties={"NEXT_DOWN": 2}, line=LineString([(1, 1), (1, 0)]))}

    def test_source_chain_preserves_tributary_join_and_flow(self):
        reaches = self.reaches()
        self.assertEqual(_downstream(reaches, 1), [1, 2])
        self.assertEqual(_downstream(reaches, 3), [3, 2])
        self.assertEqual(list(_chain_line(reaches, [3, 2]).coords), [(1, 1), (1, 0), (2, 0)])

    def test_source_cycles_and_discontinuous_next_down_rejected(self):
        reaches = self.reaches()
        reaches[2]["properties"]["NEXT_DOWN"] = 1
        with self.assertRaisesRegex(ValueError, "cycle"):
            _downstream(reaches, 1)
        reaches[2]["line"] = LineString([(100, 0), (101, 0)])
        with self.assertRaisesRegex(ValueError, "discontinuity"):
            _chain_line(reaches, [1, 2])

    def test_names_require_explicit_evidence_not_discharge(self):
        reaches = self.reaches()
        del reaches[3]
        layer = dict(sources=[dict(osm_way_id=5, name="Po")],
                     corners=[dict(corner_id="a", longitude=.25, latitude=0),
                              dict(corner_id="b", longitude=.75, latitude=0)],
                     edges=[dict(edge_id="proof", corner_ids=["a", "b"], source_way_ids=[5])])
        seed, evidence = _po_seed(reaches, layer, lambda x,y: (x,y), 1)
        self.assertEqual(seed, 1)
        self.assertEqual(evidence["osm_way_ids"], [5])
        layer["sources"][0]["name"] = None
        with self.assertRaisesRegex(ValueError, "evidence missing"):
            _po_seed(reaches, layer, lambda x,y: (x,y), 1)

    def test_unrelated_near_parallel_name_match_is_ambiguous(self):
        reaches = self.reaches()
        reaches[4] = dict(properties={"NEXT_DOWN": 0}, line=LineString([(0, .01), (1, .01)]))
        layer = dict(sources=[dict(osm_way_id=5, name="Po")],
                     corners=[dict(corner_id="a", longitude=.25, latitude=0),
                              dict(corner_id="b", longitude=.75, latitude=0)],
                     edges=[dict(edge_id="proof", corner_ids=["a", "b"], source_way_ids=[5])])
        with self.assertRaisesRegex(ValueError, "ambiguous"):
            _po_seed(reaches, layer, lambda x,y: (x,y), 1)

    def test_canonical_content_ignores_dictionary_insertion_order(self):
        self.assertEqual(canonical(dict(b=2, a=1)), canonical(dict(a=1, b=2)))
        self.assertEqual(corner_id((-1, 3)), "v:-1:3")


class StorageTests(unittest.TestCase):
    def test_budget_and_interruption_propagate_before_source_access(self):
        def exhausted():
            raise ValueError("candidate budget exceeded")
        with self.assertRaisesRegex(ValueError, "budget exceeded"):
            _regional_sources(Path("missing"), {}, (), Path("missing"), {"_check_budget": exhausted})
        def interrupt():
            raise KeyboardInterrupt()
        with self.assertRaises(KeyboardInterrupt):
            _regional_sources(Path("missing"), {}, (), Path("missing"), {"_check_budget": interrupt})

    def test_cache_path_cannot_overlap_raw_or_escape_repository(self):
        raw = Path(__file__).resolve().parents[1] / "data/raw"
        for bad in (raw, raw / "scratch", raw.parents[3] / "escaped-river-cache"):
            with self.assertRaisesRegex(ValueError, "outside raw"):
                _regional_sources(raw, {}, (), bad, {})

    def test_corrupt_regional_cache_fails_without_touching_sources(self):
        repository = Path(__file__).resolve().parents[2]
        raw = repository / "map-generation/data/raw"
        manifest = dict(assets={"hydrorivers-v10-global": dict(asset={}, sha256="a"*64)})
        bbox = (0, 0, 1, 1)
        identity = dict(schema=1, source_sha256="a"*64, bbox=list(bbox),
                        method="fiona-vsizip-bbox-complete-features-v1")
        digest = hashlib.sha256(canonical(identity)).hexdigest()
        with tempfile.TemporaryDirectory(dir=raw.parent) as folder:
            cache = Path(folder) / f"hydrorivers-{digest}.json"
            cache.write_bytes(canonical(dict(identity=identity, features=[], features_sha256="bad")))
            before = cache.read_bytes()
            with self.assertRaisesRegex(ValueError, "identity mismatch"):
                _regional_sources(raw, manifest, bbox, folder, {})
            self.assertEqual(before, cache.read_bytes())


if __name__ == "__main__":
    unittest.main()
