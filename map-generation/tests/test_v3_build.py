"""V3 policy boundaries and verified observation reuse; no raw writes."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT/'map-generation'))
from ech_mapgen import candidate_build as build
from ech_mapgen import candidate_terrain as terrain
from ech_mapgen.candidate_grid import audit


def rules():
    value = json.loads((ROOT/'assets/scenarios/northern_italy/terrain_rules_used.json').read_text())
    value.update(version=2, urban=dict(policy_version=1,metric='combined-built-proxy-v1',
        denominator='whole_hex',town_threshold=.4, city_threshold=.6,
        city_min_component=2,missing_coverage='reject'))
    return value


def cell(gid, built, water=0., snow=0.):
    return dict(global_id=gid, col=gid, row=0, elev_mean_m=0., relief_m=0.,
        terrain_audit=dict(landcover_coverage=1.,built_coverage=1.,unknown_class_fraction=0.),
        **{ch+'_fraction': value for ch,value in dict(built=built,water=water,snow=snow,
            cropland=0.,forest=0.,wetland=0.,bare=0.,grass_shrub=1-built-water-snow).items()})


class V3PolicyTests(unittest.TestCase):
    def test_whole_hex_thresholds_and_connected_city_requirement(self):
        cells=[cell(0,.399999),cell(1,.4),cell(2,.599999),cell(3,.6),cell(4,.6)]
        terrain.classify(cells,rules())
        self.assertEqual([c['urban_id'] for c in cells],[0,1,1,2,2])
        isolated=[cell(0,.7)]
        terrain.classify(isolated,rules())
        self.assertEqual(isolated[0]['urban_id'],1)

    def test_water_cannot_inflate_built_and_special_surfaces_stay_nonurban(self):
        cells=[cell(0,.31,.3),cell(1,.4,.6),cell(2,.4,0,.6)]
        terrain.classify(cells,rules())
        self.assertEqual([c['urban_id'] for c in cells],[0,0,0])
        self.assertEqual([c['special_surface_id'] for c in cells],[0,1,2])

    def test_classification_does_not_change_observations(self):
        cells=[cell(0,.61),cell(1,.62)]
        observed=copy.deepcopy(cells)
        terrain.classify(cells,rules())
        for before,after in zip(observed,cells):
            self.assertEqual({k:v for k,v in before.items() if k!='terrain_audit'},
                             {k:after[k] for k in before if k!='terrain_audit'})
        again=copy.deepcopy(cells)
        terrain.classify(again,rules())
        self.assertEqual(build.canonical(cells),build.canonical(again))

    def test_v2_keeps_old_semantics_and_v3_rejects_unknown_policy(self):
        old=json.loads((ROOT/'assets/scenarios/northern_italy/terrain_rules_used.json').read_text())
        cells=[cell(0,.24),cell(1,.44),cell(2,.44)]
        terrain.classify(cells,old)
        self.assertEqual([c['urban_id'] for c in cells],[1,2,2])
        bad=rules(); bad['urban']['metric']='population'
        with self.assertRaisesRegex(ValueError,'Unsupported V3'):
            terrain.classify(cells,bad)

    def test_configured_threshold_and_denominator_change_only_classification(self):
        cells=[cell(0,.31,.4),cell(1,.31,.4)]
        whole=copy.deepcopy(cells); terrain.classify(whole,rules())
        nonwater_rules=rules(); nonwater_rules['urban']['denominator']='nonwater'
        nonwater=copy.deepcopy(cells); terrain.classify(nonwater,nonwater_rules)
        self.assertEqual([c['urban_id'] for c in whole],[0,0])
        self.assertEqual([c['urban_id'] for c in nonwater],[1,1])
        for town,city in ((.35,.55),(.4,.6),(.5,.7)):
            variant=rules(); variant['urban'].update(town_threshold=town,city_threshold=city)
            boundary=[cell(0,town-1e-9),cell(1,town),cell(2,city),cell(3,city)]
            terrain.classify(boundary,variant)
            self.assertEqual([c['urban_id'] for c in boundary],[0,1,2,2])
        self.assertEqual([c['built_fraction'] for c in whole],[c['built_fraction'] for c in nonwater])

    def test_missing_coverage_and_unknown_denominators_fail_closed(self):
        for key,value in (('landcover_coverage',.99),('built_coverage',.99),('unknown_class_fraction',.01)):
            cells=[cell(0,.7)]; cells[0]['terrain_audit'][key]=value
            with self.assertRaisesRegex(ValueError,'coverage'):
                terrain.classify(cells,rules())
        for key,value in (('denominator','density'),('town_threshold',.6),('city_threshold',1.1),('city_min_component',0),('town_threshold',True)):
            bad=rules(); bad['urban'][key]=value
            with self.assertRaises(ValueError): terrain.classify([],bad)

    def test_nonurban_rules_and_scenario_identity_match_rust_contract(self):
        effective=rules()
        metadata={'candidate':dict(schema_version=1,scenario_version=3,urban_policy=effective['urban'],
            urban_policy_sha256=build.digest(build.canonical(effective['urban'])))}
        self.assertTrue(audit.validate_terrain_policy(metadata,effective))
        for group,key in (('mountains','relief_m'),('hills','mean_elevation_m'),
                          ('natural_cover','forest_nonwater'),('special','water_total')):
            bad=copy.deepcopy(effective); bad[group][key]+=0.01
            with self.assertRaisesRegex(ValueError,'terrain rules'):
                terrain.classify([],bad)
            with self.assertRaisesRegex(ValueError,'terrain rules'):
                audit.validate_terrain_policy(metadata,bad)
        for field,value in (('schema_version',2),('schema_version',True),('scenario_version',None),
                            ('scenario_version',2),('urban_policy_sha256','0'*64)):
            bad=copy.deepcopy(metadata); bad['candidate'][field]=value
            with self.assertRaises(ValueError): audit.validate_terrain_policy(bad,effective)
        old=json.loads((ROOT/'assets/scenarios/northern_italy/terrain_rules_used.json').read_text())
        self.assertFalse(audit.validate_terrain_policy({},old))
        self.assertFalse(audit.validate_terrain_policy({'candidate':{'schema_version':1}},old))

    def test_urban_observation_binary_agreement_and_zero_land_denominator(self):
        cells=[cell(1,.3,.5)]
        observation=dict(global_id=1,combined_whole_hex_fraction=.3,combined_nonwater_fraction=.6,
            esa_urban_whole_hex_fraction=.3,ghs_built_whole_hex_fraction=.2,
            landcover_valid_fraction=1.,built_valid_fraction=1.,unknown_landcover_fraction=0.,water_fraction=.5)
        value=dict(schema_version=1,cells=[observation])
        audit.validate_urban_observations(value,cells)
        for key,number in (('built_valid_fraction',.9),('combined_nonwater_fraction',.3),('water_fraction',.4)):
            bad=copy.deepcopy(value);bad['cells'][0][key]=number
            with self.assertRaises(ValueError):audit.validate_urban_observations(bad,cells)
        water=[cell(1,0.,1.)]
        observation.update(combined_whole_hex_fraction=0.,combined_nonwater_fraction=None,water_fraction=1.)
        audit.validate_urban_observations(value,water)
        observation['combined_nonwater_fraction']=0.
        with self.assertRaises(ValueError):audit.validate_urban_observations(value,water)

    def test_reuse_requires_pinned_hash_and_matching_sources_and_grid(self):
        with tempfile.TemporaryDirectory(dir=ROOT/'map-generation/output') as temporary:
            directory=Path(temporary)
            previous=dict(source_files={'tiny':'source-a'},base_assets={'map':'grid-a'})
            (directory/'candidate-sources.json').write_bytes(build.canonical(previous))
            (directory/'build_complete.json').write_bytes(build.canonical({'checksums_sha256':{'data':'sha'}}))
            config=dict(observation_source=str(directory),observation_content_hash='reviewed')
            with mock.patch.object(build,'validate',return_value={'canonical_content_hash':'other'}):
                with self.assertRaisesRegex(ValueError,'content hash differs'):
                    build.reviewed_observations(config,copy.deepcopy(previous))
            with mock.patch.object(build,'validate',return_value={'canonical_content_hash':'reviewed'}):
                for key in ('source_files','base_assets'):
                    changed=copy.deepcopy(previous); changed[key]={}
                    with self.assertRaisesRegex(ValueError,'identity differs'):
                        build.reviewed_observations(config,changed)
                provenance=copy.deepcopy(previous)
                self.assertEqual(build.reviewed_observations(config,provenance),directory)
                self.assertEqual(provenance['reused_observations']['canonical_content_hash'],'reviewed')


if __name__ == '__main__':
    unittest.main()
