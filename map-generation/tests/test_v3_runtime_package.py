"""Local package publication and identity checks without external GIS inputs."""

import hashlib
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
import northern_italy_v3_package as package


class RuntimePackageTest(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.source = Path(work.name) / "source"
        self.source.mkdir()
        self.destination = Path(work.name) / "installed"
        for name in package.RUNTIME:
            (self.source / name).write_bytes(name.encode())
        runtime = {name: package.sha256(self.source / name) for name in package.RUNTIME}
        for name, value in (("runtime_hashes", runtime), ("source_lock", {})):
            mocked = patch.object(package, name, return_value=value)
            mocked.start()
            self.addCleanup(mocked.stop)
        (self.source / "candidate-sources.json").write_text('{"source_files": {}}')
        checksums = {**runtime, "candidate-sources.json": package.sha256(self.source / "candidate-sources.json")}
        canonical = json.dumps(checksums, sort_keys=True, separators=(",", ":")).encode()
        (self.source / "build_complete.json").write_text(json.dumps({
            "checksums_sha256": checksums,
            "canonical_content_hash": hashlib.sha256(canonical).hexdigest(),
        }))

    def test_copies_only_runtime_and_provenance_and_preserves_existing_install(self):
        (self.source / "preview.svg").touch()
        package.install(self.source, self.destination)
        expected = {*package.RUNTIME, *package.PROVENANCE}
        self.assertEqual({p.name for p in self.destination.iterdir()}, expected)
        package.install(self.source, self.destination)
        map_file = self.destination / "northern_italy.echmap"
        map_file.write_bytes(b"other version")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            package.install(self.source, self.destination)
        self.assertEqual(map_file.read_bytes(), b"other version")

    def test_rejects_missing_sidecar_or_extra_save_bound_rivers(self):
        extra = self.source / "rivers.json"
        extra.touch()
        with self.assertRaisesRegex(ValueError, "rivers.json"):
            package.install(self.source, self.destination)
        extra.unlink()
        (self.source / "candidate-rivers.json").unlink()
        with self.assertRaises(FileNotFoundError):
            package.install(self.source, self.destination)
        self.assertFalse(self.destination.exists())
