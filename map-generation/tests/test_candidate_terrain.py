"""Small deterministic fixtures for the candidate-only source conversion."""
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from ech_mapgen import candidate_terrain as terrain
import numpy as np
from rasterio.io import MemoryFile
from rasterio.transform import from_origin
from shapely.geometry import box


class TerrainTests(unittest.TestCase):
    def test_negative_and_zero_are_not_nodata(self):
        actual = terrain.valid_values(np.array([-32768., -5., 0., 3., np.nan]), -32768)
        self.assertEqual(actual.tolist(), [False, True, True, True, False])

    def test_mix_is_explicit_and_missing_is_not_renormalized(self):
        fractions, source, coverage, unknown = terrain.class_fractions(
            np.array([30, 40, 0, 254]), np.array([True, True, False, True]),
            np.array([4., 2., 2., 2.]), 10.)
        self.assertAlmostEqual(fractions['cropland'], .32)
        self.assertAlmostEqual(sum(fractions.values()), .6)
        self.assertAlmostEqual(coverage, .8)
        self.assertAlmostEqual(unknown, .2)
        with self.assertRaisesRegex(ValueError, 'missing land cover'):
            terrain.combine_cover(fractions, 0, 0)

    def test_water_nesting_preserves_island_and_pond(self):
        result = terrain.hierarchy_water(box(0, 0, 10, 10), {
            1: box(1, 1, 9, 9), 2: box(2, 2, 8, 8),
            3: box(3, 3, 7, 7), 4: box(4, 4, 6, 6)})
        self.assertEqual(result.area, 100-64+36-16+4)
        self.assertFalse(result.covers(box(3.1, 3.1, 3.2, 3.2)))
        self.assertTrue(result.covers(box(4.1, 4.1, 4.2, 4.2)))

    def test_water_override_and_built_envelope_do_not_add_twice(self):
        cover = dict.fromkeys(terrain.CHANNELS, 0.)
        cover.update(built=.2, cropland=.5, water=.3)
        result, proxy = terrain.combine_cover(cover, .1, .4)
        self.assertAlmostEqual(sum(result.values()), 1.)
        self.assertEqual(result['built'], .4)
        self.assertEqual(result['water'], .1)
        self.assertFalse(proxy)
        water = dict.fromkeys(terrain.CHANNELS, 0.)
        water['water'] = 1.
        result, proxy = terrain.combine_cover(water, .5, 0.)
        self.assertTrue(proxy)
        self.assertEqual(result['grass_shrub'], .5)

    def test_pixel_overlap_partial_coverage_and_masks(self):
        with MemoryFile() as memory:
            with memory.open(driver='GTiff', width=2, height=2, count=1,
                             dtype='int16', crs='EPSG:4326',
                             transform=from_origin(9, 46, .01, .01), nodata=-32768) as dataset:
                dataset.write(np.array([[-5, 0], [12, -32768]], dtype='int16'), 1)
                values, valid, areas, window = terrain.overlap_samples(dataset, box(9.005, 45.985, 9.025, 45.995))
                self.assertIn(0., values[valid])
                self.assertGreater(areas[~valid].sum(), 0)
                self.assertLess(sum(areas), 2_000_000)
                self.assertEqual((window.width, window.height), (2, 2))

    def test_45n_seam_area_has_one_owner(self):
        polygon = box(9.005, 44.995, 9.015, 45.005)
        fractions = []
        to_area = terrain.pyproj.Transformer.from_crs('EPSG:4326', 'EPSG:3035', always_xy=True)
        total = terrain.transform(to_area.transform, polygon).area
        for north, code in [(45., 10), (45.02, 50)]:
            with MemoryFile() as memory:
                with memory.open(driver='GTiff', width=2, height=2, count=1,
                                 dtype='uint8', crs='EPSG:4326',
                                 transform=from_origin(9, north, .01, .01), nodata=0) as dataset:
                    dataset.write(np.full((2, 2), code, dtype='uint8'), 1)
                    values, valid, areas, _ = terrain.overlap_samples(dataset, polygon)
                    fractions.append(sum(areas[valid])/total)
        self.assertAlmostEqual(sum(fractions), 1, places=5)
        self.assertAlmostEqual(fractions[0], .5, places=3)

    def test_auxiliary_is_proven_not_every_missing_crs(self):
        class Auxiliary:
            width, height, units = 2, 33600, ('degrees_north',)
            def tags(self, band=None):
                return {'NETCDF_VARNAME': 'lat_bnds'} if band else {'lat#bounds': 'lat_bnds'}
        array = Auxiliary()
        self.assertTrue(terrain.auxiliary_coordinate_array(array))
        array.width = 100
        self.assertFalse(terrain.auxiliary_coordinate_array(array))

    def test_explicit_elevation_variable_selection(self):
        self.assertEqual(terrain.ELEVATION_VARIABLES, {
            'mean': 'surface_altitude', 'minimum': 'surface_altitude_minimum',
            'maximum': 'surface_altitude_maximum'})
        class WrongVariable:
            def tags(self, band=None):
                return {'NETCDF_VARNAME': 'lat_bnds'}
        with self.assertRaisesRegex(ValueError, 'wrong GMTED variable'):
            terrain.inspect_elevation(WrongVariable(), 'mean')

    def test_all_class_mixtures_sum_to_one(self):
        for code, weights in terrain.CLASS_WEIGHTS.items():
            self.assertAlmostEqual(sum(weights.values()), 1, msg=str(code))
            self.assertTrue(set(weights).issubset(terrain.CHANNELS))

    def test_budget_failure_happens_before_source_reads(self):
        def budget_failure():
            raise ValueError('candidate workspace budget')
        with self.assertRaisesRegex(ValueError, 'workspace budget'):
            terrain.build_terrain([], {}, Path('missing'), {}, {'_check_budget': budget_failure})

    def test_area_units_reject_degrees(self):
        with self.assertRaisesRegex(ValueError, 'equal-area projection in metres'):
            terrain.build_terrain([{'global_id': 1}], {}, Path('missing'), {},
                                  {'terrain_rules': {}, 'terrain_area_crs': 'EPSG:4326'})

    def test_ghsl_area_is_extensive_not_density(self):
        polygon = box(9, 45, 9.01, 45.01)
        project = terrain.pyproj.Transformer.from_crs('EPSG:4326', 'ESRI:54009', always_xy=True)
        area_polygon = terrain.transform(project.transform, polygon)
        left, bottom, right, top = area_polygon.bounds
        with MemoryFile() as memory:
            with memory.open(driver='GTiff', width=4, height=4, count=1,
                             dtype='uint32', crs='ESRI:54009',
                             transform=from_origin(left-1000, top+1000, 1000, 1000), nodata=4294967295) as dataset:
                dataset.write(np.full((4, 4), 250000, dtype='uint32'), 1)
                values, valid, areas, _ = terrain.overlap_samples(dataset, polygon, dataset.crs)
                allocated = np.sum(values[valid]*areas[valid]/1_000_000)
                self.assertAlmostEqual(allocated/area_polygon.area, .25, places=10)

    def test_existing_dense_component_and_crop_semantics(self):
        rules = json.loads((Path(__file__).resolve().parents[2]/'assets/scenarios/northern_italy/terrain_rules_used.json').read_text())
        cells = []
        for index in range(3):
            cell = dict(global_id=index, row=0, col=index, elev_mean_m=0., relief_m=10., terrain_audit={})
            cell.update({ch+'_fraction': 0. for ch in terrain.CHANNELS})
            cell.update(built_fraction=.4 if index < 2 else .15,
                        cropland_fraction=.6 if index < 2 else .85)
            cells.append(cell)
        terrain.classify(cells, rules)
        self.assertEqual([c['urban_id'] for c in cells], [2, 2, 1])
        self.assertTrue(all(c['settlement_boundary_uncertain'] for c in cells))


if __name__ == '__main__':
    unittest.main()
