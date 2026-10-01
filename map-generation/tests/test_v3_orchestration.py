"""Policy edits affect derived output identities, not extracted observations."""
import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest

ROOT=Path(__file__).resolve().parents[2]
sys.path.insert(0,str(ROOT/'map-generation'))
from ech_mapgen import candidate_build as build


class PolicyCacheTests(unittest.TestCase):
    def test_policy_edit_keeps_lake_and_observation_identity(self):
        config=build.load_config(build.V3_CONFIG)
        provenance=dict(configuration=config,source_files={'gshhg-2.3.7':{'sha256':'source'}},
            base_assets={'grid':'fixed'},code={'candidate_places.py':'adapter','candidate_build.py':'export'})
        initial=build.lake_fingerprint(provenance)
        changed=copy.deepcopy(provenance)
        changed['configuration']['terrain_rules']['urban']['town_threshold']=.35
        changed['configuration']['terrain_rules']['urban']['city_threshold']=.55
        self.assertEqual(build.lake_fingerprint(changed),initial)
        self.assertEqual(changed['configuration']['observation_content_hash'],
                         config['observation_content_hash'])
        self.assertNotEqual(build.stage_fingerprint(changed),build.stage_fingerprint(provenance))
        for mutate in (
            lambda p:p['configuration']['places'].update(lake_minimum_cell_fraction=.2),
            lambda p:p['source_files']['gshhg-2.3.7'].update(sha256='changed'),
            lambda p:p['base_assets'].update(grid='changed'),
        ):
            value=copy.deepcopy(provenance); mutate(value)
            self.assertNotEqual(build.lake_fingerprint(value),initial)

    def test_effective_policy_hash_and_override(self):
        initial=build.load_config(build.V3_CONFIG)
        policy=initial['terrain_rules']['urban']
        self.assertEqual(initial['urban_policy_sha256'],build.digest(build.canonical(policy)))
        with tempfile.TemporaryDirectory(dir=ROOT/'map-generation/data') as temporary:
            path=Path(temporary)/'policy.json'
            alternative=dict(policy,town_threshold=.35,city_threshold=.55)
            path.write_bytes(build.canonical(alternative))
            changed=build.load_config(build.V3_CONFIG,path)
            self.assertEqual(changed['terrain_rules']['urban'],alternative)
            self.assertNotEqual(changed['urban_policy_sha256'],initial['urban_policy_sha256'])
            self.assertEqual(changed['observation_content_hash'],initial['observation_content_hash'])

    def test_undefined_nonwater_fraction_stays_null(self):
        cell=dict(global_id=1,built_fraction=0.,water_fraction=1.,terrain_audit=dict(
            source_channel_fractions={'built':0.},built_fraction=0.,landcover_coverage=1.,
            built_coverage=1.,unknown_class_fraction=0.))
        observation=build.urban_observations([cell])['cells'][0]
        self.assertIsNone(observation['combined_nonwater_fraction'])
        self.assertEqual(observation['combined_whole_hex_fraction'],0.)


if __name__ == '__main__':
    unittest.main()
