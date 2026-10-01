"""Bounded orchestration fixtures and comparison with the actual Rust export.

The safety fixtures use a tiny separate store under repository-local test temp.
They never call the downloader or mutate the real raw store. The grid comparison
is separate real-data evidence and explicitly skips if its Rust export is absent.
"""
import json
import io
import copy
import os
from pathlib import Path
import shutil
import sys
import tempfile
import unittest
from contextlib import redirect_stderr
from unittest import mock

REPOSITORY = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPOSITORY/'map-generation'))
from ech_mapgen import candidate_build as build
from ech_mapgen import candidate_grid as grid_module


class OrchestrationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='candidate-build-tests-',
                                                     dir=REPOSITORY/'map-generation/data')
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.raw = self.root/'map-generation/data/raw'
        self.work = self.root/'map-generation/data/candidate-work'
        self.output = self.root/'map-generation/output/candidate'
        self.raw.mkdir(parents=True)
        self.work.mkdir(parents=True)
        self.output.mkdir(parents=True)
        self.source = self.raw/'tiny.bin'
        self.source.write_bytes(b'unchanged source')
        self.manifest = {'assets': {'tiny': {'asset': {'relative_path': 'tiny.bin'},
            'bytes': self.source.stat().st_size, 'sha256': build.digest(self.source.read_bytes())}}}
        (self.raw/'manifest.json').write_bytes(build.canonical(self.manifest))
        (self.raw/'.echelon-store.json').write_bytes(build.canonical({'store_id': 'fixture'}))
        (self.raw/'landcover-catalogue.json').write_bytes(b'{}')
        (self.root/'map-generation/raw-data-location.local.json').write_bytes(build.canonical({
            'raw_root': 'map-generation/data/raw', 'storage': 'repo', 'store_id': 'fixture'}))
        self.patch = mock.patch.multiple(build, ROOT=self.root, RAW=self.raw, WORK=self.work, OUTPUT=self.output)
        self.patch.start()
        self.addCleanup(self.patch.stop)
        self.disk = mock.patch.object(build.shutil, 'disk_usage', return_value=shutil._ntuple_diskusage(
            100_000_000_000, 0, 100_000_000_000))
        self.disk.start()
        self.addCleanup(self.disk.stop)
        self.config = {'workspace_budget_bytes': 2_000_000_000, 'minimum_free_bytes': 22_000_000_000}
        self.budget = build.Budget(self.config)

    def test_source_bytes_and_metadata_preserved_by_checkpoint(self):
        before = {p.name: p.read_bytes() for p in self.raw.iterdir()}
        manifest, state_before = build.source_state()
        self.assertEqual(manifest, self.manifest)
        result, resumed = build.cache_stage('terrain', 'a'*64, lambda: {'cells': [1, 2]}, False, self.budget)
        self.assertFalse(resumed)
        self.assertEqual(result['cells'], [1, 2])
        self.assertEqual(state_before, build.source_state()[1])
        self.assertEqual(before, {p.name: p.read_bytes() for p in self.raw.iterdir()})

    def test_raw_write_rejected_before_mutation(self):
        before = self.source.read_bytes()
        with self.assertRaisesRegex(ValueError, 'raw data'):
            self.budget.write(self.source, b'replacement')
        self.assertEqual(self.source.read_bytes(), before)

    def test_offline_verify_receipt_reused_only_for_matching_state(self):
        state = build.source_state()[1]
        completed = mock.Mock(returncode=0, stdout='fixture verified\n', stderr='')
        with mock.patch.object(build.subprocess, 'run', return_value=completed) as process:
            build.verify_once(self.budget, state)
            self.assertIn('reused', build.verify_once(self.budget, state))
            process.assert_called_once()
            self.assertEqual(process.call_args.args[0][-1], 'verify')
            changed = dict(state, metadata={'changed': 'identity'})
            build.verify_once(self.budget, changed)
            self.assertEqual(process.call_count, 2)

    def test_grid_source_escape_rejected_before_grid_read(self):
        configuration = self.root/'configuration.json'
        configuration.write_bytes(build.canonical(dict(self.config,
            grid_source=str(REPOSITORY.parent), expected_cells=2230, expected_parents=16)))
        with mock.patch.object(grid_module, 'read_grid') as reader, redirect_stderr(io.StringIO()) as errors:
            result = build.main(['preflight', '--config', str(configuration), '--output', str(self.output)])
        self.assertEqual(result, 2)
        reader.assert_not_called()
        self.assertIn('escapes', errors.getvalue())

    def test_external_raw_root_rejected_before_metadata_read(self):
        with mock.patch.object(build, 'RAW', REPOSITORY.parent):
            with self.assertRaisesRegex(ValueError, 'escapes'):
                build.source_state()

    def test_budget_failure_leaves_published_output_unchanged(self):
        original = self.output/'published.json'
        original.write_bytes(b'complete')
        limited = build.Budget(dict(self.config, workspace_budget_bytes=8))
        with self.assertRaisesRegex(ValueError, 'storage limit'):
            limited.write(self.work/'large', b'123456789')
        self.assertEqual(original.read_bytes(), b'complete')
        self.assertFalse((self.work/'large').exists())
        self.assertFalse((self.work/'large.partial').exists())

    def test_free_space_floor_and_weakened_limits_rejected(self):
        with self.assertRaisesRegex(ValueError, 'weaken'):
            build.Budget(dict(self.config, workspace_budget_bytes=2_000_000_001))
        with self.assertRaisesRegex(ValueError, 'weaken'):
            build.Budget(dict(self.config, minimum_free_bytes=21_999_999_999))
        with mock.patch.object(build.shutil, 'disk_usage', return_value=shutil._ntuple_diskusage(
                30_000_000_000, 8_000_000_000, 22_000_000_000)):
            with self.assertRaisesRegex(ValueError, 'storage limit'):
                self.budget.write(self.work/'one-byte', b'x')

    def test_output_paths_reject_escape_root_and_raw(self):
        for path in (self.root/'outside', self.raw, self.root/'map-generation/output',
                     self.root/'map-generation/output/../../data/raw'):
            with self.subTest(path=str(path)), self.assertRaises(ValueError):
                build.output_path(path)
        self.assertEqual(build.output_path(self.output), self.output.resolve())

    def test_directory_alias_to_raw_is_rejected(self):
        alias = self.root/'map-generation/output/raw-alias'
        try:
            alias.symlink_to(self.raw, target_is_directory=True)
        except OSError as error:
            if os.name != 'nt':
                self.skipTest(f'Filesystem does not permit directory symlink fixture: {error}')
            # NTFS junction creation needs no symlink privilege. Both ends stay
            # inside this fixture; TemporaryDirectory removes the junction itself.
            import _winapi
            create_junction = getattr(_winapi, 'CreateJunction', None)
            if create_junction is None:
                self.skipTest(f'No directory alias fixture available: {error}')
            create_junction(str(self.raw), str(alias))
        with self.assertRaises(ValueError):
            build.output_path(alias/'candidate')
        with self.assertRaises(ValueError):
            build.tree_bytes(alias)

    def test_partial_hardlink_cannot_overwrite_raw(self):
        """A predictable partial path must never follow a pre-existing hardlink."""
        partial = self.work/'checkpoint.json.partial'
        try:
            os.link(self.source, partial)
        except OSError as error:
            self.skipTest(f'Filesystem does not support hardlink fixture: {error}')
        before = self.source.read_bytes()
        try:
            self.budget.write(self.work/'checkpoint.json', b'new payload')
        except (OSError, ValueError):
            pass
        self.assertEqual(self.source.read_bytes(), before, 'partial hardlink modified protected raw source')

    def test_complete_checkpoint_resume_checks_content_and_identity(self):
        fingerprint = 'b'*64
        value = {'population': 42.125, 'missing': None}
        build.cache_stage('population', fingerprint, lambda: value, False, self.budget)
        producer = mock.Mock(side_effect=AssertionError('producer should not run'))
        self.assertEqual(build.cache_stage('population', fingerprint, producer, True, self.budget), (value, True))
        checkpoint = self.work/'checkpoints'/f'population-{fingerprint}.json'
        initial = json.loads(checkpoint.read_text())
        for change in ({'identity': 'wrong'}, {'result': {'population': 100}}):
            checkpoint.write_bytes(build.canonical(dict(initial, **change)))
            with self.assertRaisesRegex(ValueError, 'identity/content mismatch'):
                build.cache_stage('population', fingerprint, producer, True, self.budget)
        producer.assert_not_called()

    def test_new_identity_runs_producer(self):
        build.cache_stage('terrain', 'old', lambda: [1], False, self.budget)
        producer = mock.Mock(return_value=[2])
        self.assertEqual(build.cache_stage('terrain', 'new', producer, True, self.budget), ([2], False))
        producer.assert_called_once()

    def test_interrupted_producer_never_publishes_checkpoint(self):
        published = self.output/'complete'
        published.write_bytes(b'working candidate')
        def interrupt():
            raise KeyboardInterrupt()
        with self.assertRaises(KeyboardInterrupt):
            build.cache_stage('terrain', 'interrupted', interrupt, False, self.budget)
        self.assertFalse((self.work/'checkpoints/terrain-interrupted.json').exists())
        self.assertEqual(published.read_bytes(), b'working candidate')
        self.assertEqual(build.cache_stage('terrain', 'interrupted', lambda: [3], True, self.budget), ([3], False))

    def test_interrupted_checkpoint_write_keeps_previous_candidate(self):
        published = self.output/'complete'
        published.write_bytes(b'working candidate')
        def interrupt_before_publication(path, destination):
            raise KeyboardInterrupt()
        with mock.patch.object(Path, 'replace', interrupt_before_publication):
            with self.assertRaises(KeyboardInterrupt):
                build.cache_stage('terrain', 'write-interrupted', lambda: [1, 2], False, self.budget)
        self.assertFalse((self.work/'checkpoints/terrain-write-interrupted.json').exists())
        self.assertTrue(list((self.work/'checkpoints').glob('*.partial')))
        self.assertEqual(published.read_bytes(), b'working candidate')
        self.assertEqual(build.cache_stage('terrain', 'write-interrupted', lambda: [1, 2], True, self.budget), ([1, 2], False))

    def test_canonical_hash_stable_across_key_order_and_timestamps(self):
        self.assertEqual(build.canonical({'b': 2, 'a': [1, None]}), build.canonical({'a': [1, None], 'b': 2}))
        (self.output/'a').write_bytes(b'alpha')
        (self.output/'b').write_bytes(b'beta')
        first = build.content_hash(self.output, ['b', 'a'])
        os.utime(self.output/'a', (10000, 10000))
        (self.output/'diagnostics.json').write_bytes(b'{"time": 999}')
        self.assertEqual(build.content_hash(self.output, ['a', 'b']), first)
        with self.assertRaises(ValueError):
            build.canonical({'invalid': float('nan')})

    def test_numeric_dictionary_keys_survive_json_and_checkpoint_roundtrip(self):
        result = {10: {'terrain_counts': {10: 5, 2: 8}, 'rows': [{3: 'third', 1: 'first'}]},
                  2: {'coverage': 1.0, 'optional': None}}
        initial_bytes = build.canonical(result)
        restored = json.loads(initial_bytes)
        self.assertEqual(build.canonical(restored), initial_bytes)
        self.assertEqual(build.digest(build.canonical(restored)), build.digest(initial_bytes))
        self.assertEqual(restored['10']['terrain_counts'], {'10': 5, '2': 8})
        first, cached = build.cache_stage('mixed-keys', 'numeric-key-fixture', lambda: result, False, self.budget)
        self.assertFalse(cached)
        producer = mock.Mock(side_effect=AssertionError('verified checkpoint should be reused'))
        second, cached = build.cache_stage('mixed-keys', 'numeric-key-fixture', producer, True, self.budget)
        self.assertTrue(cached)
        self.assertEqual(build.canonical(first), build.canonical(second))
        producer.assert_not_called()

    def test_source_identity_ignores_mtime_but_source_state_detects_change(self):
        package = self.root/'map-generation/ech_mapgen'
        package.mkdir()
        (package/'adapter.py').write_bytes(b'# fixture')
        base = self.root/'base'
        base.mkdir()
        (base/'map').write_bytes(b'grid')
        config = dict(self.config, grid_source='base')
        state = build.source_state()[1]
        identity = build.identity(config, state)
        prior_identity_hash = build.digest(build.canonical(identity))
        stat = self.source.stat()
        os.utime(self.source, ns=(stat.st_atime_ns, stat.st_mtime_ns+1_000_000))
        changed = build.source_state()[1]
        self.assertNotEqual(changed, state)
        self.assertEqual(build.identity(config, changed), identity)
        config['candidate_policy'] = 'new'
        self.assertNotEqual(build.digest(build.canonical(build.identity(config, changed))),
                            prior_identity_hash)

    def test_stage_key_excludes_export_code_but_keeps_processing_inputs(self):
        provenance = {
            'code': {'candidate_build.py': 'export-a', 'candidate_terrain.py': 'terrain-a',
                     'candidate_population.py': 'population-a', 'candidate_grid.py': 'grid-a'},
            'source_files': {'elevation': {'sha256': 'source-a'}},
            'configuration': {'terrain_policy': 'conversion-v1'},
            'base_assets': {'northern_italy.echmap': 'v2-a'},
            'environment': {'rasterio': '1.4.4'},
        }
        initial = build.stage_fingerprint(provenance)
        changed = copy.deepcopy(provenance)
        changed['code']['candidate_build.py'] = 'export-b'
        self.assertEqual(build.stage_fingerprint(changed), initial)
        self.assertNotEqual(build.digest(build.canonical(changed)), build.digest(build.canonical(provenance)))
        for section, key, value in (
            ('code', 'candidate_terrain.py', 'terrain-b'),
            ('code', 'candidate_population.py', 'population-b'),
            ('code', 'candidate_grid.py', 'grid-b'),
            ('source_files', 'elevation', {'sha256': 'source-b'}),
            ('configuration', 'terrain_policy', 'conversion-v2'),
            ('base_assets', 'northern_italy.echmap', 'v2-b'),
            ('environment', 'rasterio', 'different-version'),
        ):
            with self.subTest(section=section, key=key):
                changed = copy.deepcopy(provenance)
                changed[section][key] = value
                self.assertNotEqual(build.stage_fingerprint(changed), initial)

    def test_binary_river_summary_keeps_existing_enum(self):
        """Discharge classes 1/2 must not become legacy canal/other-waterway."""
        import argparse
        base = self.root/'base'
        base.mkdir()
        (base/'terrain_rules_used.json').write_bytes(b'{}')
        config = dict(self.config, grid_source='base')
        cells = [{'global_id': i, 'river_class': 0, 'terrain_audit': {}} for i in (1, 2, 3)]
        stages = {
            'terrain': [{c['global_id']: dict(c) for c in cells}, {}],
            'population': [{}, {}],
            'rivers': {'rivers': {'edges': [
                {'river_class': 1, 'cells': [{'global_hex_id': 1}]},
                {'river_class': 2, 'cells': [{'global_hex_id': 2}]}]}}
        }
        def stage(name, *args):
            return stages[name], True
        with mock.patch.object(build, 'verify_once', return_value='fixture verified'), \
             mock.patch.object(build, 'identity', return_value={'fixture': True}), \
             mock.patch.object(build, 'stage_fingerprint', return_value='fixture'), \
             mock.patch.object(grid_module, 'read_grid', return_value=({}, cells, b'')), \
             mock.patch.object(build, 'cache_stage', side_effect=stage), \
             mock.patch.object(build, 'write_export', side_effect=RuntimeError('export captured')) as exporter:
            with self.assertRaisesRegex(RuntimeError, 'export captured'):
                build.build(argparse.Namespace(resume=True, output=self.output), config, self.budget, {}, {})
        updated = exporter.call_args.args[1]
        self.assertEqual([c['river_class'] for c in updated], [3, 3, 0])


class CurrentV2GridTests(unittest.TestCase):
    def test_original_binary_roundtrip_and_partial_membership(self):
        directory = REPOSITORY/'assets/scenarios/northern_italy'
        grid, cells, original = grid_module.read_grid(directory)
        self.assertEqual(grid_module.encode(cells, original), original)
        self.assertEqual(len(cells), 2230)
        membership = json.loads((directory/'macro_membership.json').read_text())
        self.assertEqual(len(membership['macros']), 16)
        self.assertEqual(sum(len(m['members']) for m in membership['macros']), len(cells))
        self.assertEqual(sum(m['complete'] for m in membership['macros']), 4)
        self.assertEqual(min(len(m['members']) for m in membership['macros']), 23)
        self.assertEqual(max(len(m['members']) for m in membership['macros']), 217)
        for parent in membership['macros']:
            self.assertEqual([cells[i]['global_id'] for i in parent['members']], parent['member_global_ids'])
            self.assertTrue(all(cells[i]['macro_index'] == parent['macro_index'] for i in parent['members']))

    def test_python_agrees_with_actual_rust_grid_contract_all_cells(self):
        contract_file = REPOSITORY/'map-generation/reports/candidate-grid-contract.local.json'
        if not contract_file.exists():
            self.skipTest('Real Rust grid export unavailable; run ech_mapgen grid-contract first')
        contract = json.loads(contract_file.read_text(encoding='utf-8'))
        grid, cells, _ = grid_module.read_grid(REPOSITORY/'assets/scenarios/northern_italy')
        self.assertEqual(len(cells), len(contract['cells']))
        self.assertEqual(contract['schema_version'], 1)
        self.assertEqual(contract['side_names'], ['NE', 'NW', 'W', 'SW', 'SE', 'E'])
        self.assertEqual(contract['neighbor_axial_deltas'], [[1, 0], [0, 1], [-1, 1], [-1, 0], [0, -1], [1, -1]])
        self.assertEqual(contract['corner_offsets'], [list(v) for v in grid_module.audit.VERTICES])
        for key, value in grid.items():
            self.assertEqual(contract['grid'][key], value, key)
        origin_row, origin_col = contract['origin_row'], contract['origin_col']
        def coordinate(cell):
            return (cell['row']-origin_row,
                    -(cell['col']+(cell['row']+1)//2)+origin_col+(origin_row+1)//2)
        by_coordinate = {coordinate(c): c for c in cells}
        by_id = {c['global_id']: c for c in cells}
        negative = boundary = reciprocal = 0
        for rust in contract['cells']:
            cell = by_id[rust['global_id']]
            self.assertEqual(divmod(cell['global_id'], grid['columns']), (rust['row'], rust['col']))
            q, r = coordinate(cell)
            self.assertEqual((rust['q'], rust['r']), (q, r))
            negative += q < 0 or r < 0
            self.assertEqual(rust['macro_id'], cell['macro_index'])
            self.assertEqual(rust['corners'], [list(v) for v in grid_module.audit.cell_vertices(cell)])
            for key in ('center_x_m', 'center_y_m', 'longitude', 'latitude'):
                self.assertEqual(rust[key], cell[key], f'{cell["global_id"]}:{key}')
            cell_edges = set(grid_module.audit.edges(grid_module.audit.cell_vertices(cell)))
            for neighbor, (dq, dr) in zip(rust['neighbors'], contract['neighbor_axial_deltas']):
                self.assertEqual((neighbor['q'], neighbor['r']), (q+dq, r+dr))
                other = by_coordinate.get((q+dq, r+dr))
                self.assertEqual(neighbor['global_id'], other['global_id'] if other else None)
                if other is None:
                    boundary += 1
                else:
                    reciprocal += 1
                    other_edges = set(grid_module.audit.edges(grid_module.audit.cell_vertices(other)))
                    self.assertEqual(len(cell_edges & other_edges), 1)
        self.assertGreater(negative, 1000)
        self.assertGreater(boundary, 0)
        self.assertGreater(reciprocal, 10000)


if __name__ == '__main__':
    unittest.main()
