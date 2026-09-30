#!/usr/bin/env python3
"""Offline metadata inspection of Echelon's existing downloader 1.1.x store.

Place beside download_raw_data.py. No downloads, extraction, hex generation,
source rewriting, or historical population scaling. See README.md, iteration 4.
"""
from __future__ import annotations

import argparse
from collections import Counter
from datetime import datetime, timezone
import importlib
import json
import math
import os
from pathlib import Path, PurePosixPath
import re
import shutil
import sys
from typing import Any
import zipfile

__version__ = "0.1.0"
GB = 1_000_000_000
MAX_JSON = 20 * 1024 * 1024
MAX_REPORT = 10 * 1024 * 1024
GROUPS = {"elevation", "landcover", "rivers", "shorelines", "population",
          "builtup", "settlements", "countries"}
REQUIREMENTS = {"numpy": "numpy", "rasterio": "rasterio", "fiona": "fiona"}


class InspectionError(RuntimeError):
    """An actionable local inspection failure, not permission to redownload."""


def clean(value: Any) -> Any:
    """Bound metadata values and produce JSON without NaN/Infinity tokens."""
    if value is None or isinstance(value, (str, bool, int)):
        return value[:4000] if isinstance(value, str) else value
    if isinstance(value, float):
        return value if math.isfinite(value) else str(value)
    if isinstance(value, dict):
        return {str(k): clean(v) for k, v in list(value.items())[:256]}
    if isinstance(value, (list, tuple)):
        return [clean(v) for v in value[:256]]
    if hasattr(value, "tolist"):
        return clean(value.tolist())
    return str(value)[:4000]


def repo_default() -> Path:
    for start in (Path(__file__).resolve().parent, Path.cwd().resolve()):
        for candidate in (start, *start.parents):
            if (candidate / "Cargo.toml").is_file():
                return candidate
    raise InspectionError("Cannot find Cargo.toml. Use --repo with the game checkout path.")


def local_path(base: Path, candidate: Path) -> Path:
    """Resolve symlinks/junctions; reject escapes and different volumes."""
    base = base.resolve()
    resolved = candidate.resolve()
    if resolved != base and base not in resolved.parents:
        raise InspectionError(f"Path escapes the permitted directory: {candidate}")
    existing = resolved
    while not existing.exists():
        existing = existing.parent
    if existing.stat().st_dev != base.stat().st_dev:
        raise InspectionError(f"Different volume is not allowed: {candidate}")
    return resolved


def safe_member(name: str) -> str:
    # These characters have special meanings to zip/GDAL path parsers.
    if not name or any(c in name for c in ("\\", ":", "!", "{", "}", "\x00")):
        raise InspectionError(f"Unsafe archive/manifest path: {name!r}")
    p = PurePosixPath(name)
    if p.is_absolute() or ".." in p.parts:
        raise InspectionError(f"Unsafe archive/manifest path: {name!r}")
    return name


def read_json(path: Path) -> dict[str, Any]:
    if not path.is_file() or path.stat().st_size > MAX_JSON:
        raise InspectionError(f"Missing or unexpectedly large metadata file: {path}")
    with path.open("r", encoding="utf-8-sig") as source:
        result = json.load(source)
    if not isinstance(result, dict):
        raise InspectionError(f"Expected a JSON object at {path}")
    return result


def load_store(repo: Path) -> tuple[Path, dict[str, Any]]:
    if not (repo / "Cargo.toml").is_file():
        raise InspectionError("--repo must point to the game checkout containing Cargo.toml.")
    raw = local_path(repo, repo / "map-generation/data/raw")
    if not raw.is_dir():
        raise InspectionError(f"Raw store not found: {raw}. Do not redownload without checking the path.")
    pointer = read_json(local_path(repo, repo / "map-generation/raw-data-location.local.json"))
    marker = read_json(local_path(raw, raw / ".echelon-store.json"))
    if pointer.get("storage") != "repo" or not pointer.get("store_id"):
        raise InspectionError("Missing repository-only downloader store identity.")
    if pointer.get("store_id") != marker.get("store_id"):
        raise InspectionError("Store marker and location pointer disagree. No source files were changed.")
    target = pointer.get("raw_root")
    if not isinstance(target, str) or not target:
        raise InspectionError("Store pointer has no raw_root.")
    configured = Path(target)
    if not configured.is_absolute():
        configured = repo / configured
    if local_path(repo, configured) != raw:
        raise InspectionError("Pointer does not identify this repository's data/raw directory.")
    manifest = read_json(local_path(raw, raw / "manifest.json"))
    assets = manifest.get("assets")
    if manifest.get("schema") != 1 or not isinstance(assets, dict) or not 1 <= len(assets) <= 2048:
        raise InspectionError("Unsupported, empty, or unexpectedly large downloader manifest.")
    return raw, manifest


def dependencies() -> tuple[dict[str, Any], list[str]]:
    # Force off before importing GDAL/PROJ wrappers. Only local paths are opened.
    os.environ["PROJ_NETWORK"] = "OFF"
    os.environ["GDAL_PAM_ENABLED"] = "NO"
    found: dict[str, Any] = {"python": sys.version.split()[0], "executable": sys.executable}
    errors: list[str] = []
    for module in REQUIREMENTS:
        try:
            obj = importlib.import_module(module)
            found[module] = getattr(obj, "__version__", "unknown")
        except Exception as exc:
            errors.append(f"{module}: {type(exc).__name__}: {exc}")
    if "rasterio" in found:
        try:
            import rasterio
            with rasterio.Env() as env:
                drivers = env.drivers()
            found["rasterio_gdal"] = rasterio.__gdal_version__
            found["rasterio_required_drivers"] = {n: n in drivers for n in ("GTiff", "netCDF")}
            for name in ("GTiff", "netCDF"):
                if name not in drivers:
                    errors.append(f"Rasterio's GDAL lacks {name}. This is an environment issue, not a failed download.")
        except Exception as exc:
            errors.append(f"GDAL driver check: {exc}")
    if "fiona" in found:
        import fiona
        found["fiona_shapefile_read"] = "r" in fiona.supported_drivers.get("ESRI Shapefile", "")
        if not found["fiona_shapefile_read"]:
            errors.append("Fiona cannot read ESRI Shapefile in this environment.")
    return found, errors


def raster_layer(source: Any, sample: bool) -> dict[str, Any]:
    import numpy as np
    from rasterio.windows import Window
    data: dict[str, Any] = {
        "driver": source.driver, "width": source.width, "height": source.height,
        "bands": source.count, "dtypes": list(source.dtypes),
        "crs": source.crs.to_string() if source.crs else None,
        "crs_wkt": source.crs.to_wkt() if source.crs else None,
        "bounds_in_source_crs": list(source.bounds), "resolution_in_source_crs": list(source.res),
        "transform": list(source.transform)[:6], "nodata": list(source.nodatavals),
        "block_shapes": [list(v) for v in source.block_shapes],
        "scales": list(source.scales), "offsets": list(source.offsets),
        "units": list(source.units), "descriptions": list(source.descriptions),
        "dataset_tags": dict(list(source.tags().items())[:64]),
    }
    # Calculate only; NEVER allocate a whole-grid array.
    data["uncompressed_band_array_bytes_estimate"] = sum(
        source.width * source.height * np.dtype(t).itemsize for t in source.dtypes)
    data["array_estimate_note"] = "Excludes masks/caches/copies; NOT disk size or required RAM for windowed processing."
    if source.count:
        data["first_band_tags"] = dict(list(source.tags(1).items())[:64])
    if sample and source.count and source.width and source.height:
        width, height = min(16, source.width), min(16, source.height)
        col, row = max(0, (source.width - width) // 2), max(0, (source.height - height) // 2)
        pixels = source.read(1, window=Window(col, row, width, height), masked=True)
        values = pixels.compressed()
        finite = values[np.isfinite(values)]
        data["central_sample"] = {
            "window_col_row_width_height": [col, row, width, height],
            "unmasked_count": int(values.size), "finite_count": int(finite.size),
            "raw_min": float(finite.min()) if finite.size else None,
            "raw_max": float(finite.max()) if finite.size else None,
            "note": "Tiny read smoke test only, not representative terrain statistics. Scale/offset not applied.",
        }
    return clean(data)


def inspect_raster(path: str, kind: str, sample: bool) -> list[dict[str, Any]]:
    import rasterio
    expected = "netCDF" if kind == "netcdf" else "GTiff"
    result = []
    with rasterio.open(path, "r", driver=expected) as source:
        children = source.subdatasets
        if source.count:
            result.append(raster_layer(source, sample))
        if len(children) > 64:
            raise InspectionError("Unexpectedly many raster subdatasets; inspect manually before proceeding.")
    for child in children:
        # GDAL generated these from the local NetCDF opened above; never accept a URL.
        if not child.upper().startswith("NETCDF:") or "http" in child.lower():
            raise InspectionError(f"Unexpected nonlocal/unsupported subdataset: {child}")
        with rasterio.open(child, "r", driver="netCDF") as sub:
            entry = raster_layer(sub, sample)
            entry["subdataset"] = child
            result.append(entry)
    if not result:
        raise InspectionError("No readable raster bands found.")
    return result


def inspect_vector(path: str) -> dict[str, Any]:
    import fiona
    # Metadata only. Do not list(), spatially filter, or materialize all features.
    with fiona.open(path, "r", enabled_drivers=["ESRI Shapefile"]) as layer:
        return clean({"driver": layer.driver, "crs": layer.crs.to_string() if layer.crs else None,
                      "crs_wkt": layer.crs_wkt or None, "bounds_in_source_crs": list(layer.bounds),
                      "feature_count": len(layer), "geometry_type": layer.schema.get("geometry"),
                      "fields": dict(layer.schema.get("properties", {})),
                      "geometry_validity_checked": False})


def inspect_archive(path: Path, group: str, sample: bool) -> dict[str, Any]:
    with zipfile.ZipFile(path) as archive:
        infos = archive.infolist()
        if len(infos) > 4096:
            raise InspectionError("Unexpectedly many ZIP members; automatic inspection stopped.")
        files = [i for i in infos if not i.is_dir()]
        names = []
        for info in files:
            names.append(safe_member(info.filename))
            if info.flag_bits & 1:
                raise InspectionError("Encrypted ZIP member is not supported.")
        if len(set(names)) != len(names):
            raise InspectionError("Duplicate ZIP member paths are ambiguous.")
        out: dict[str, Any] = {
            "member_count": len(files), "summed_member_bytes": sum(i.file_size for i in files),
            "member_sizes_are_not_ram_requirement": True, "crc_full_scan_performed": False,
            "members": [{"name": i.filename, "bytes": i.file_size,
                         "packed_bytes": i.compress_size} for i in files], "layers": [],
        }
        for name in sorted(names):
            ext = PurePosixPath(name).suffix.lower()
            if ext not in (".shp", ".tif", ".tiff"):
                continue
            local = f"/vsizip/{{{path.as_posix()}}}/{name}"
            entry: dict[str, Any] = {"member": name}
            try:
                if ext == ".shp":
                    entry.update(inspect_vector(local))
                    siblings = {n.lower() for n in names}
                    base = str(PurePosixPath(name).with_suffix(""))
                    missing = [s for s in (".shx", ".dbf") if (base + s).lower() not in siblings]
                    if missing:
                        raise InspectionError(f"Missing shapefile sidecars: {missing}")
                else:
                    entry["rasters"] = inspect_raster(local, "tiff", sample)
            except Exception as exc:
                entry["error"] = f"{type(exc).__name__}: {exc}"
            out["layers"].append(entry)
        if group == "settlements":
            candidates = [n for n in names if PurePosixPath(n).name == "cities500.txt"]
            if len(candidates) != 1:
                raise InspectionError("Expected exactly one cities500.txt in settlement ZIP.")
            with archive.open(candidates[0]) as stream:
                line = stream.readline(64 * 1024)
            if len(line) >= 64 * 1024:
                raise InspectionError("Unexpectedly long first settlement row.")
            cells = line.decode("utf-8").rstrip("\r\n").split("\t")
            if len(cells) != 19:
                raise InspectionError(f"Expected 19 GeoNames columns, found {len(cells)}.")
            lat, lon = float(cells[4]), float(cells[5])
            if not (-90 <= lat <= 90 and -180 <= lon <= 180):
                raise InspectionError("Invalid coordinates in first settlement record.")
            out["first_settlement_row"] = {
                "id": int(cells[0]), "name": cells[1], "latitude": lat, "longitude": lon,
                "feature_class": cells[6], "feature_code": cells[7], "country_code": cells[8],
                "field_count": len(cells), "all_rows_validated": False}
        elif not out["layers"]:
            raise InspectionError("ZIP has no recognized GIS layers for this group.")
    return out


def inspect_asset(key: str, record: dict[str, Any], raw: Path, sample: bool) -> dict[str, Any]:
    result: dict[str, Any] = {"key": key, "errors": [], "warnings": []}
    try:
        asset = record["asset"]
        result.update({"group": asset["group"], "kind": asset["kind"],
                       "relative_path": asset["relative_path"], "source_page": asset.get("source_page"),
                       "receipt_sha256": record.get("sha256"), "hash_rechecked_by_inspector": False})
        safe_member(asset["relative_path"])
        path = local_path(raw, raw / asset["relative_path"])
        if not path.is_file():
            raise InspectionError(f"Recorded source file is missing: {path}")
        result["bytes"] = path.stat().st_size
        expected = record.get("bytes", asset.get("size"))
        if not isinstance(expected, int) or expected != result["bytes"]:
            raise InspectionError(f"File length differs from receipt: expected {expected}, got {result['bytes']}")
        if not re.fullmatch(r"[0-9a-fA-F]{64}", record.get("sha256", "")):
            raise InspectionError("Missing recorded SHA-256. Use the downloader's verification tools.")
        kind = asset["kind"]
        if kind in ("netcdf", "tiff"):
            result["rasters"] = inspect_raster(str(path), kind, sample)
        elif kind == "zip":
            result["archive"] = inspect_archive(path, asset["group"], sample)
        elif kind == "text":
            with path.open("rb") as stream:
                preview = stream.read(4096)
            result["text_prefix"] = preview.decode("utf-8-sig", errors="replace")[:500]
        else:
            raise InspectionError(f"Unsupported kind: {kind!r}")
        rasters = list(result.get("rasters", []))
        for layer in result.get("archive", {}).get("layers", []):
            if "error" in layer:
                result["errors"].append(f"{layer['member']}: {layer['error']}")
            rasters.extend(layer.get("rasters", []))
            if "fields" in layer and not layer.get("crs"):
                result["warnings"].append(f"{layer['member']}: missing coordinate reference system.")
        for index, raster in enumerate(rasters):
            if not raster.get("crs"):
                result["warnings"].append(f"Raster {index}: CRS not recognized; inspect metadata before processing.")
        # A pair of dimensions/CRS bounds is not a data-coverage or geometry proof.
        result["status"] = "ERROR" if result["errors"] else ("WARNING" if result["warnings"] else "OK")
    except Exception as exc:
        result["errors"].append(f"{type(exc).__name__}: {exc}")
        result["status"] = "ERROR"
    return result


def report_markdown(report: dict[str, Any]) -> str:
    s = report["summary"]
    lines = ["# Echelon raw-data inspection", "", f"Inspector: {__version__}",
             f"Status: **{s['status']}**", f"Recorded files: {s['recorded_assets']}",
             f"Readable metadata: {s['files_without_errors']}; file errors: {s['file_errors']}",
             f"Recorded source bytes found: {s['source_bytes_found'] / GB:.3f} GB", "",
             "This is not a generated map, full geographic audit, or fresh whole-file checksum verification.",
             "No sources were downloaded, extracted, changed, or rescaled.", "",
             "## Issues requiring review", ""]
    for text in report["errors"] + report["warnings"]:
        lines.append(f"- {text}")
    if not report["errors"] and not report["warnings"]:
        lines.append("No catalogue or metadata issues were found by these checks.")
    lines += ["", "## Files", "", "| Group | File | Status | GB |", "|---|---|---|---:|"]
    for item in report["assets"]:
        name = item.get("relative_path", item["key"]).replace("|", "\\|")
        lines.append(f"| {item.get('group', '?')} | `{name}` | {item['status']} | {item.get('bytes', 0) / GB:.3f} |")
    lines += ["", "## What remains", "",
              "Run downloader verify separately for full-file hashes. Resolve any errors/warnings.",
              "Read the existing Northern Italy grid and export contracts before generating hexes.",
              "Do not treat raster bounding boxes as proof of valid data everywhere inside them.",
              "Do not interpret an uncompressed whole-array estimate as a need to load that array into RAM.",
              "The JSON companion contains CRS, bounds, shapes, fields, NoData and source details.", ""]
    return "\n".join(lines)


def atomic_report(path: Path, data: bytes, floor: int) -> None:
    if len(data) > MAX_REPORT:
        raise InspectionError("Report exceeded the 10 MiB output limit.")
    if shutil.disk_usage(path.parent).free < floor + len(data) + MAX_REPORT:
        raise InspectionError("Insufficient report space above the configured free-space floor.")
    temp = path.with_name(path.name + ".tmp")
    if temp.exists():
        raise InspectionError(f"Existing temporary report {temp}; review it before retrying.")
    try:
        with temp.open("xb") as out:
            out.write(data)
        os.replace(temp, path)
    finally:
        if temp.exists():
            temp.unlink()


def inspect_store(repo: Path, sample: bool, floor: int, environment: dict[str, Any]) -> tuple[dict[str, Any], Path]:
    raw, manifest = load_store(repo)
    out_dir = local_path(repo, repo / "map-generation/reports")
    # Do not clobber sources via a reports junction targeting data/raw.
    if out_dir == raw or raw in out_dir.parents or out_dir in raw.parents:
        raise InspectionError("Reports directory overlaps the raw store.")
    if shutil.disk_usage(repo).free < floor + 2 * MAX_REPORT:
        raise InspectionError("Not enough free space above the 22 GB default floor. No data were changed.")
    out_dir.mkdir(parents=True, exist_ok=True)
    for name in ("raw-data-inspection.json", "raw-data-inspection.md"):
        local_path(out_dir, out_dir / name)
        local_path(out_dir, out_dir / (name + ".tmp"))
    report: dict[str, Any] = {
        "schema_version": 1, "inspector_version": __version__,
        "inspected_at_utc": datetime.now(timezone.utc).isoformat(), "repo": str(repo),
        "raw_root": str(raw), "environment": environment, "sample_rasters": sample,
        "network_requests_made_by_script": False, "archives_extracted": False,
        "source_hashes_rechecked": False, "map_generated": False, "errors": [], "warnings": [], "assets": [],
    }
    records = manifest["assets"]
    observed = {r.get("asset", {}).get("group") for r in records.values() if isinstance(r, dict)}
    missing = sorted(GROUPS - observed)
    if missing:
        report["errors"].append("Required source groups absent: " + ", ".join(missing))
    complete = manifest.get("last_completed_selection", {})
    report["last_completed_selection"] = complete
    if not GROUPS <= set(complete.get("groups", [])):
        report["warnings"].append("Manifest has no completed full-group selection; review acquisition completeness.")
    absent = sorted(set(complete.get("asset_keys", [])) - set(records))
    if absent:
        report["errors"].append("Last completed selection references missing records: " + ", ".join(absent))
    for i, (key, record) in enumerate(sorted(records.items()), 1):
        print(f"[{i}/{len(records)}] Inspecting {key} ...", flush=True)
        item = inspect_asset(key, record, raw, sample)
        report["assets"].append(item)
        report["errors"].extend(f"{key}: {e}" for e in item["errors"])
        report["warnings"].extend(f"{key}: {e}" for e in item["warnings"])
        print(f"  {item['status']}", flush=True)
    counts = Counter(item["status"] for item in report["assets"])
    report["summary"] = {
        "status": "ISSUES_FOUND" if report["errors"] else ("COMPLETED_WITH_WARNINGS" if report["warnings"] else "METADATA_CHECKS_PASSED"),
        "recorded_assets": len(records), "files_without_errors": len(records) - counts["ERROR"],
        "file_errors": counts["ERROR"], "warning_count": len(report["warnings"]),
        "source_bytes_found": sum(a.get("bytes", 0) for a in report["assets"]),
        "free_space_bytes_at_end": shutil.disk_usage(repo).free,
        "not_checked": ["full geographic coverage", "all geometries/pixels", "historical target populations",
                        "game grid compatibility", "all ZIP CRCs", "full-file hashes (run downloader verify)"],
    }
    return report, out_dir


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", action="version", version=f"Echelon source inspector {__version__}")
    parser.add_argument("--repo", type=Path, help="Game checkout containing Cargo.toml; otherwise autodetect.")
    parser.add_argument("--doctor", action="store_true", help="Only check interpreter, packages and format drivers; no source reads/reports.")
    parser.add_argument("--sample-rasters", action="store_true", help="Additionally read a central <=16x16 window of each raster; not a geographic quality audit.")
    parser.add_argument("--keep-free-gb", type=float, default=22.0, help="Total protected free space including headroom; default 22 decimal GB.")
    args = parser.parse_args(argv)
    try:
        if not math.isfinite(args.keep_free_gb) or args.keep_free_gb < 1:
            raise InspectionError("--keep-free-gb must be a finite value of at least 1 GB.")
        environment, missing = dependencies()
        if args.doctor or missing:
            print(json.dumps(environment, indent=2))
            for issue in missing:
                print("ENVIRONMENT ISSUE: " + issue)
            if missing:
                print("Install the supplied requirements-inspect.txt with this same Python interpreter.")
                print("Do not redownload sources to fix missing packages/drivers. No source files were touched.")
            return 2 if missing else 0
        repo = (args.repo or repo_default()).resolve()
        print(f"Echelon source inspector {__version__}; OFFLINE; repository {repo}")
        import rasterio
        import fiona
        # No writable sidecars; use only memory caches and local archives.
        with rasterio.Env(GDAL_PAM_ENABLED="NO", GDAL_CACHEMAX=64 * 1024 * 1024), fiona.Env(GDAL_PAM_ENABLED="NO"):
            report, destination = inspect_store(repo, args.sample_rasters, int(args.keep_free_gb * GB), environment)
        atomic_report(destination / "raw-data-inspection.json",
                      json.dumps(report, indent=2, ensure_ascii=False, allow_nan=False).encode("utf-8"), int(args.keep_free_gb * GB))
        atomic_report(destination / "raw-data-inspection.md", report_markdown(report).encode("utf-8"), int(args.keep_free_gb * GB))
        print("\n" + json.dumps(report["summary"], indent=2))
        print(f"Reports: {destination}")
        print("Raw files unchanged. No map generated. No whole-file hashes rechecked by this inspector.")
        return 2 if report["errors"] else 0
    except KeyboardInterrupt:
        print("Stopped. Raw files unchanged; rerun inspection when ready.", file=sys.stderr)
        return 130
    except (InspectionError, OSError, ValueError, KeyError, TypeError) as exc:
        print(f"INSPECTION STOPPED: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    if sys.version_info < (3, 10):
        raise SystemExit("Python 3.10+ is required.")
    raise SystemExit(main())
