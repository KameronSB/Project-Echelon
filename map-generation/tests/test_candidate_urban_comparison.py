"""Synthetic checks for denominator comparisons and source-proxy audit."""
from copy import deepcopy
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ech_mapgen import urban_comparison as comparison


def observed(gid, col):
    channels = dict(built=.3, cropland=0., forest=0., grass_shrub=.2,
                    wetland=0., water=.5, bare=0., snow=0.)
    audit = dict(source_channel_fractions=channels, gshhg_water_fraction=.5,
        built_fraction=.1, built_area_m2=100000., landcover_coverage=1.,
        built_coverage=1., unknown_class_fraction=0.)
    return dict(global_id=gid, col=col, row=0, terrain_audit=audit,
        elev_mean_m=0., elev_min_m=0., elev_max_m=0., relief_m=0.,
        **{channel+"_fraction": value for channel,value in channels.items()})


class Sink:
    def __init__(self):
        self.files = {}

    def check(self):
        pass

    def write(self, path, content):
        self.files[path.name] = content


class UrbanComparisonTests(unittest.TestCase):
    def test_audit_distinguishes_proxy_building_area_and_denominator(self):
        records, report = comparison.audit_observations([observed(1, 0)])
        self.assertEqual(records[1]["ghsl_built_whole_hex_fraction"], .1)
        self.assertEqual(records[1]["combined_built_whole_hex_fraction"], .3)
        self.assertEqual(records[1]["combined_built_nonwater_fraction"], .6)
        self.assertEqual(report["maximum_stored_formula_error"], 0)

    def test_inconsistent_stored_fraction_is_rejected(self):
        cell = observed(1, 0)
        cell["built_fraction"] = .31
        with self.assertRaisesRegex(ValueError, "Stored Built"):
            comparison.audit_observations([cell])

    def test_pure_water_nonwater_fraction_is_unavailable_not_zero(self):
        cell = observed(1, 0)
        cell.update(built_fraction=0.,water_fraction=1.,grass_shrub_fraction=0.)
        cell["terrain_audit"].update(gshhg_water_fraction=1.,built_fraction=0.,built_area_m2=0.)
        cell["terrain_audit"]["source_channel_fractions"].update(built=0.,water=1.,grass_shrub=0.)
        records, _ = comparison.audit_observations([cell])
        self.assertEqual(records[1]["combined_built_whole_hex_fraction"], 0.)
        self.assertIsNone(records[1]["combined_built_nonwater_fraction"])

    def test_source_incomplete_esa_coverage_is_not_renormalized(self):
        cell = observed(1, 0)
        cell["terrain_audit"]["source_channel_fractions"]["grass_shrub"] = .1
        with self.assertRaisesRegex(ValueError, "missing land cover"):
            comparison.audit_observations([cell])

    def test_shared_classification_isolates_denominator_and_keeps_observations(self):
        cells = [observed(1, 0), observed(2, 1)]
        original = deepcopy(cells)
        rules = json.loads((Path(__file__).resolve().parents[2]/"assets/scenarios/northern_italy/terrain_rules_used.json").read_text())
        grid = dict(origin_x_m=0., origin_y_m=0., projected_micro_side_m=3000.)
        sink = Sink()
        with tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parents[1]) as directory:
            report, files = comparison.build_comparison(cells,grid,dict(settlements=[]),rules,Path(directory),sink)
        policies = {p["id"]: p for p in report["policies"]}
        self.assertEqual(policies["existing_10_35_nonwater"]["counts"]["city"], 2)
        self.assertEqual(policies["10_35_whole_hex"]["counts"]["town"], 2)
        self.assertEqual(policies["40_60_whole_hex"]["counts"]["natural"], 2)
        self.assertEqual(policies["40_60_nonwater"]["counts"]["city"], 2)
        self.assertEqual(cells, original)
        self.assertEqual(set(files), set(sink.files))

    def test_comparison_rejects_missing_ghsl_coverage_for_v3(self):
        cells = [observed(1, 0), observed(2, 1)]
        cells[0]["terrain_audit"]["built_coverage"] = .5
        rules = json.loads((Path(__file__).resolve().parents[2]/"assets/scenarios/northern_italy/terrain_rules_used.json").read_text())
        with self.assertRaises(ValueError):
            comparison.build_comparison(cells, {}, dict(settlements=[]), rules, Path("."), Sink())


if __name__ == "__main__":
    unittest.main()
