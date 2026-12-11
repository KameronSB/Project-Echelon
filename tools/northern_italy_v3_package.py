"""Install or verify the frozen Northern Italy V3 runtime using only local files."""

import argparse
import hashlib
import json
import shutil
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
GEN = ROOT / "map-generation"
DESTINATION = GEN / "output/northern-italy-v3"
RUNTIME = (
    "northern_italy.echmap", "northern_italy_metadata.json",
    "northern_italy_macrohexes.geojson", "macro_membership.json",
    "terrain_catalogue.json", "terrain_rules_used.json", "candidate-data.json",
    "candidate-places.json", "candidate-rivers.json", "urban-observations.json",
)
PROVENANCE = ("candidate-sources.json", "build_complete.json")


def read_json(file):
    return json.loads(file.read_text(encoding="utf-8"))


def sha256(file):
    with file.open("rb") as stream:
        digest = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def check_files(directory, expected):
    for name, checksum in expected.items():
        if sha256(directory / name) != checksum:
            raise ValueError(f"SHA-256 mismatch for {directory / name}")


def source_lock():
    receipts = read_json(GEN / "reports/raw-data-inspection.json")["assets"]
    return {
        asset["key"]: {"sha256": asset["receipt_sha256"], "bytes": asset["bytes"],
                       "relative_path": asset["relative_path"]}
        for asset in receipts
    }


def check_source_receipts(directory):
    if read_json(directory / "candidate-sources.json")["source_files"] != source_lock():
        raise ValueError(f"Source inventory differs from the frozen V3 inputs in {directory}")


def runtime_hashes():
    audit = read_json(GEN / "reports/v3-geographic-labels/source-audit.json")["asset_sha256"]
    return {name: audit[name] for name in RUNTIME}


def verify(directory):
    if (directory / "rivers.json").exists():
        raise ValueError(f"Unexpected rivers.json would change V3 save identity in {directory}")
    expected = runtime_hashes()
    check_files(directory, expected)
    complete = read_json(directory / "build_complete.json")
    declared = complete["checksums_sha256"]
    if not isinstance(declared, dict) or any(declared.get(name) != value for name, value in expected.items()):
        raise ValueError("Build manifest does not describe the frozen V3 runtime files")
    canonical = json.dumps(declared, sort_keys=True, separators=(",", ":")).encode("utf-8")
    if hashlib.sha256(canonical).hexdigest() != complete["canonical_content_hash"]:
        raise ValueError("Invalid canonical checksum in build manifest")
    check_files(directory, {"candidate-sources.json": declared["candidate-sources.json"]})
    check_source_receipts(directory)


def install(source, destination):
    verify(source)
    if destination.exists():
        verify(destination)
        return
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as temporary:
        staged = Path(temporary) / "package"
        staged.mkdir()
        for name in (*RUNTIME, *PROVENANCE):
            shutil.copyfile(source / name, staged / name)
        verify(staged)
        staged.rename(destination)


def rebuild_config():
    # Builder 0.2 records different producer metadata than the frozen 0.1
    # observation build. Accept its new manifest only after comparing the
    # measured inputs to V3 classification with their original reviewed bytes.
    config = read_json(GEN / "northern-italy/v3.json")
    observations = ROOT / config["observation_source"]
    expected = runtime_hashes()
    check_files(observations, {
        "candidate-data.json": expected["candidate-data.json"],
        "candidate-rivers.json": expected["candidate-rivers.json"],
        "northern_italy.echmap": "89943cf7c5d3b48af5df1e16331d5050a8d2884dc24d1263de3a57f270ede675",
        "terrain-audit.json": "1e78358973efe7758c4e4b17b32f0b4508edff5b37268fa4e6624b531d8fd5e6",
        "diagnostic-geographic-rivers.geojson": "97c2a8e7caa2b0498b636d2fe91e9a5b17121f4c854cf55e0985c5ea79b7af5b",
    })
    check_source_receipts(observations)
    config["observation_content_hash"] = read_json(observations / "build_complete.json")["canonical_content_hash"]
    output = GEN / "northern-italy/v3-rebuild.local.json"
    contents = json.dumps(config, indent=2, ensure_ascii=False) + "\n"
    if output.exists() and output.read_text(encoding="utf-8") == contents:
        return output
    with output.open("x", encoding="utf-8") as stream:
        stream.write(contents)
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    verify_cmd = commands.add_parser("verify", help="check a package against the recorded V3 hashes")
    verify_cmd.add_argument("directory", type=Path, nargs="?", default=DESTINATION)
    install_cmd = commands.add_parser("install", help="copy the verified package to this checkout")
    install_cmd.add_argument("source", type=Path)
    install_cmd.add_argument("--destination", type=Path, default=DESTINATION)
    raw_cmd = commands.add_parser("verify-raw", help="check all 76 raw files before rebuilding")
    raw_cmd.add_argument("directory", type=Path, nargs="?", default=GEN / "data/raw")
    commands.add_parser("rebuild-config", help="pin a locally reproduced, byte-verified observation build")
    args = parser.parse_args()
    try:
        if args.command == "verify-raw":
            locked = {item["relative_path"]: item["sha256"] for item in source_lock().values()}
            check_files(args.directory, locked)
            print(f"Verified {len(locked)} frozen V3 source files in {args.directory}")
        elif args.command == "rebuild-config":
            print(f"Verified observation inputs. Local build configuration: {rebuild_config()}")
        else:
            if args.command == "install":
                install(args.source, args.destination)
                directory = args.destination
            else:
                verify(args.directory)
                directory = args.directory
            print(f"Verified {len(RUNTIME)} Northern Italy V3 runtime files and their provenance in {directory}")
    except (OSError, ValueError, KeyError, TypeError) as error:
        print(f"Northern Italy V3 package: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
