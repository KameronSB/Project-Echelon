#!/usr/bin/env python3
"""Download a reusable Echelon GLOBAL baseline, inside this repository only.
Python 3.10+, standard library only. Downloader release 1.1.1.

    py download_raw_data.py plan
    py download_raw_data.py fetch
    py download_raw_data.py verify
    py download_raw_data.py status

No bulk transfer occurs in `plan`. `fetch` asks for confirmation. No extraction,
GIS conversion, pip installs, game changes or historical population estimates.
All writes stay inside <repo>/map-generation; there is no external-drive fallback.
Raw-store cap: 10 GB. Transfer cap: 10 GB/run. Free reserve: 20 GB + 2 GB headroom.
These are safety limits, NOT predicted dataset sizes. Archives are not extracted.
All GB arguments use decimal GB (1,000,000,000 bytes), not GiB.
"""
from __future__ import annotations

import argparse
import contextlib
import ctypes
import hashlib
import http.client
import json
import math
import os
from pathlib import Path
import re
import shutil
import socket
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid
import zipfile
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from typing import Any, Iterator

__version__ = "1.1.1"
GB = 1_000_000_000
CHUNK = 1024 * 1024
META_LIMIT = 12 * 1024 * 1024
META_TOTAL_LIMIT = 64 * 1024 * 1024
_metadata_received = 0
USER_AGENT = "Project-Echelon-MapData/1.1.1 (Python urllib; single-stream downloads)"
GROUPS = {"elevation", "landcover", "rivers", "shorelines", "population", "builtup", "settlements", "countries"}
PC_BASE = "https://planetarycomputer.microsoft.com"
PC_STAC = PC_BASE + "/api/stac/v1"
GHS = "https://jeodpp.jrc.ec.europa.eu/ftp/jrc-opendata/GHSL"
ZENODO = "https://zenodo.org/records/14537811"


class DataError(RuntimeError):
    """A safe, actionable stop rather than a silently incomplete download."""


class TransientError(DataError):
    pass


def now() -> str:
    return datetime.now(timezone.utc).isoformat()


def size_text(n: int) -> str:
    return f"{n / GB:.3f} GB ({n / 2**30:.3f} GiB)"


def safe_url(url: str) -> str:
    """Never persist temporary cloud signatures or print credentials."""
    p = urllib.parse.urlsplit(url)
    return urllib.parse.urlunsplit((p.scheme, p.netloc, p.path, "", ""))


def validated_https(url: str) -> str:
    p = urllib.parse.urlsplit(url)
    if p.scheme != "https" or not p.netloc or p.username or p.password:
        raise DataError("Only HTTPS source URLs without embedded credentials are allowed.")
    return url


class HTTPSRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        validated_https(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


OPENER = urllib.request.build_opener(HTTPSRedirect())


def request(url: str, method: str = "GET", headers: dict[str, str] | None = None):
    validated_https(url)
    h = {"User-Agent": USER_AGENT, "Accept-Encoding": "identity"}
    h.update(headers or {})
    req = urllib.request.Request(url, method=method, headers=h)
    try:
        return OPENER.open(req, timeout=60)
    except urllib.error.HTTPError as exc:
        code = exc.code
        exc.close()
        error = TransientError if code in (408, 429, 500, 502, 503, 504) else DataError
        raise error(f"HTTP {code} from {safe_url(url)}. Source may be unavailable; no substitute is selected.") from None
    except (urllib.error.URLError, TimeoutError, socket.timeout, ConnectionError) as exc:
        raise TransientError(f"Connection failed for {safe_url(url)} ({type(exc).__name__}).") from None


def get_json(url: str) -> dict[str, Any]:
    global _metadata_received
    for attempt in range(3):
        try:
            with request(url, headers={"Accept": "application/json"}) as r:
                data = r.read(META_LIMIT + 1)
                _metadata_received += len(data)
                if _metadata_received > META_TOTAL_LIMIT:
                    raise DataError("Metadata traffic exceeded 64 MiB; discovery stopped before bulk acquisition.")
                if len(data) > META_LIMIT:
                    raise DataError("Metadata response exceeds 12 MiB; refusing an unbounded response.")
                try:
                    j = json.loads(data)
                except (ValueError, UnicodeError):
                    raise DataError(f"Expected JSON, not a login/error page: {safe_url(url)}") from None
                if not isinstance(j, dict):
                    raise DataError("Expected a JSON object.")
                return j
        except TransientError:
            if attempt == 2:
                raise
            time.sleep(2 ** (attempt + 1))
    raise AssertionError("unreachable")


def save_json(path: Path, data: dict[str, Any]) -> None:
    tmp = path.with_name(path.name + ".tmp")
    path.parent.mkdir(parents=True, exist_ok=True)
    with tmp.open("w", encoding="utf-8", newline="\n") as f:
        json.dump(data, f, indent=2, sort_keys=True, ensure_ascii=False)
        f.write("\n")
        f.flush()
        os.fsync(f.fileno())
    os.replace(tmp, path)


def read_json(path: Path) -> dict[str, Any]:
    try:
        obj = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as exc:
        raise DataError(f"Cannot read {path}: {type(exc).__name__}") from None
    if not isinstance(obj, dict):
        raise DataError(f"Expected a JSON object in {path}.")
    return obj


@dataclass
class Asset:
    key: str
    group: str
    relative_path: str
    url: str
    kind: str
    source_page: str
    attribution: str
    notes: str = ""
    expected_md5: str | None = None
    expected_sha256: str | None = None
    pc_signed: bool = False
    size: int | None = None
    etag: str | None = None
    last_modified: str | None = None
    item_id: str | None = None
    bbox: list[float] | None = None
    cached: bool = False
    error: str | None = None

    def disk_path(self, root: Path) -> Path:
        rel = Path(self.relative_path)
        if rel.is_absolute() or any(p in ("..", "") for p in rel.parts):
            raise DataError("Unsafe relative filename in source catalogue.")
        p = root / rel
        if root.resolve() not in p.resolve().parents:
            raise DataError("Raw-data path escapes its configured store.")
        return p

    def record(self) -> dict[str, Any]:
        return asdict(self)


# Elevation files are an explicitly identified NetCDF conversion of USGS data,
# NOT an unmodified USGS archive. MD5s are published with the fixed Zenodo record.
ELEVATION_MD5 = {
    15: {"mean": "ea3bd49693d6482b5e97b47e3af314dd", "minimum": "9962e3a49fb3e8375c9952e4923cede3", "maximum": "ad27124c78b15e78a65f973d035d640a"},
    30: {"mean": "5b6c47502ae8d03b8718349655d5cd95", "minimum": "96362720a98541efd1f09f9689df7384", "maximum": "3ce164a65aeabf1eae4eb7563c1de0ef"},
}


def static_assets(arcsec: int) -> list[Asset]:
    out = []
    for stat in ("mean", "minimum", "maximum"):
        fn = f"GMTED2010_{stat}_{arcsec}arcsec.nc4"
        out.append(Asset(
            f"gmted-{stat}-{arcsec}", "elevation", "elevation/" + fn,
            ZENODO + "/files/" + fn + "?download=1", "netcdf", ZENODO,
            "USGS GMTED2010; NetCDF conversion deposited by Christopher Holmes, 2024, DOI 10.5281/zenodo.14537811.",
            "Inspect NoData and polar coverage. Do not treat missing elevation as zero. This is a format-converted input, not the original USGS ArcGrid archive.",
            expected_md5=ELEVATION_MD5[arcsec][stat]))
    out.append(Asset(
        "hydrorivers-v10-global", "rivers", "rivers/HydroRIVERS_v10_shp.zip",
        "https://data.hydrosheds.org/file/HydroRIVERS/HydroRIVERS_v10_shp.zip", "zip",
        "https://www.hydrosheds.org/products/hydrorivers",
        "HydroRIVERS v1; Lehner and Grill (2013); HydroSHEDS licence and required attribution apply.",
        "Global river reaches, not measured widths or verified bridges. Edge fitting is a later processing stage."))
    out.append(Asset(
        "gshhg-2.3.7", "shorelines", "shorelines/gshhg-shp-2.3.7.zip",
        "https://www.soest.hawaii.edu/pwessel/gshhg/gshhg-shp-2.3.7.zip", "zip",
        "https://www.soest.hawaii.edu/pwessel/gshhg/",
        "GSHHG 2.3.7; Wessel and Smith; preserve the supplied LGPL notices.",
        "Archive includes several detail levels. Do not use its administrative borders as the scenario political map.",
        expected_sha256="8dbbe7e071e77e9e75f2d639239099ebca8d5c16d6a07df8169729d49f15cf41"))
    for product, group in (("GHS_POP", "population"), ("GHS_BUILT_S", "builtup")):
        stem = f"{product}_E2020_GLOBE_R2023A_54009_1000"
        folder = f"{GHS}/{product}_GLOBE_R2023A/{stem}/V1-0/"
        fn = stem + "_V1_0.zip"
        out.append(Asset(
            f"{product.lower()}-2020-1000", group, group + "/" + fn, folder + fn,
            "zip", folder, "European Commission Joint Research Centre, GHSL R2023A; retain accompanying copyright/attribution.",
            "Modern 2020 estimate. Projected Mollweide 1 km grid. Population and built-up area are different quantities."))
        out.append(Asset(f"{product.lower()}-notice", group, group + "/copyright.txt",
                         folder + "copyright.txt", "text", folder,
                         "GHSL supplied copyright notice."))
    out.append(Asset(
        "geonames-cities500", "settlements", "settlements/cities500.zip",
        "https://download.geonames.org/export/dump/cities500.zip", "zip",
        "https://download.geonames.org/export/dump/", "GeoNames; attribution under the supplied CC-BY terms.",
        "Rolling source frozen by this downloader after first successful acquisition. Do not add place-population values to the population raster."))
    out.append(Asset("geonames-readme", "settlements", "settlements/geonames-readme.txt",
                     "https://download.geonames.org/export/dump/readme.txt", "text",
                     "https://download.geonames.org/export/dump/", "GeoNames file layout and licence information."))
    out.append(Asset(
        "naturalearth-countries", "countries", "countries/ne_10m_admin_0_countries.zip",
        "https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_admin_0_countries.zip", "zip",
        "https://www.naturalearthdata.com/downloads/10m-cultural-vectors/10m-admin-0-countries/",
        "Natural Earth; retain source/version metadata; public-domain dataset.",
        "10m means 1:10 million scale, NOT ten metres. Modern statistical mask, not verified historical borders. Frozen after first download."))
    return out


def validate_landcover_version(item: dict[str, Any]) -> None:
    """Accept the provider's documented 'v2.1.1' spelling, not a different product.

    Upstream stactools COG examples use v2.1.1 in item properties while the
    collection summary lists 2.1.1. Only strip one optional v/V and whitespace;
    missing, malformed or genuinely different versions remain hard failures.
    """
    props = item.get("properties", {})
    value = props.get("esa_cci_lc:version")
    normalized = value.strip() if isinstance(value, str) else ""
    if normalized[:1].lower() == "v":
        normalized = normalized[1:]
    if normalized != "2.1.1":
        iid = str(item.get("id", "<missing item ID>"))[:160]
        raise DataError(
            f"Land-cover version mismatch on item {iid}: "
            f"esa_cci_lc:version={value!r}; expected '2.1.1' or 'v2.1.1'. "
            "Missing/other versions are NOT accepted. No replacement dataset downloaded."
        )


def landcover_assets() -> tuple[list[Asset], dict[str, Any]]:
    """Discover ALL global 2020 COG tiles, never an arbitrary first page."""
    collection = get_json(PC_STAC + "/collections/esa-cci-lc")
    params = {
        "collections": "esa-cci-lc",
        "datetime": "2020-01-01T00:00:00Z/2020-12-31T23:59:59Z",
        "limit": "100",
    }
    next_url: str | None = PC_STAC + "/search?" + urllib.parse.urlencode(params)
    seen_pages: set[str] = set()
    items: dict[str, dict[str, Any]] = {}
    matched: int | None = None
    for _ in range(100):
        if not next_url:
            break
        if next_url in seen_pages or not next_url.startswith(PC_STAC + "/"):
            raise DataError("Unexpected or cyclic STAC pagination; refusing an incomplete global tile list.")
        seen_pages.add(next_url)
        page = get_json(next_url)
        features = page.get("features")
        if not isinstance(features, list):
            raise DataError("STAC response has no feature list; refusing incomplete discovery.")
        context = page.get("context") or {}
        if not isinstance(context, dict):
            raise DataError("Malformed STAC context metadata.")
        advertised = page.get("numberMatched", context.get("matched"))
        if advertised is not None:
            if not isinstance(advertised, int) or isinstance(advertised, bool) or advertised < 0:
                raise DataError("Unexpected STAC matched count; review catalogue metadata.")
            if matched is not None and advertised != matched:
                raise DataError("STAC matched count changed during pagination; retry discovery.")
            matched = advertised
        for item in features:
            if not isinstance(item, dict) or not isinstance(item.get("properties"), dict):
                raise DataError("Malformed STAC item; no bulk download allowed.")
            props = item.get("properties", {})
            dt = props.get("datetime") or props.get("start_datetime") or ""
            if not str(dt).startswith("2020-"):
                raise DataError("STAC returned a year other than 2020; selection needs review.")
            validate_landcover_version(item)
            if item.get("collection") != "esa-cci-lc":
                raise DataError("STAC returned a different collection.")
            iid = item.get("id")
            if not isinstance(iid, str) or not iid:
                raise DataError("STAC item is missing a usable identifier.")
            if iid in items:
                raise DataError("Repeated STAC item; global catalogue completeness requires review.")
            items[iid] = item
        next_links = [link for link in page.get("links", []) if link.get("rel") == "next"]
        if len(next_links) > 1:
            raise DataError("Ambiguous STAC pagination.")
        if next_links:
            link = next_links[0]
            if link.get("method", "GET").upper() != "GET":
                raise DataError("Provider now requires a different STAC pagination method; update the adapter.")
            next_url = urllib.parse.urljoin(next_url, link["href"])
        else:
            next_url = None
    if next_url or not items:
        raise DataError("Land-cover discovery is empty or incomplete; no bulk download is permitted.")
    if matched is not None and len(items) != matched:
        raise DataError(f"Incomplete land-cover catalogue: got {len(items)} of {matched} advertised items.")
    out = []
    for iid, item in sorted(items.items()):
        safe_id = re.sub(r"[^A-Za-z0-9_.-]", "_", iid)[:100]
        safe_id += "_" + hashlib.sha256(iid.encode()).hexdigest()[:12]
        for band in ("lccs_class", "processed_flag"):
            detail = item.get("assets", {}).get(band)
            if not detail or "href" not in detail:
                raise DataError(f"Missing {band} on STAC item {iid}.")
            href = safe_url(validated_https(detail["href"]))
            if urllib.parse.urlsplit(href).netloc != "landcoverdata.blob.core.windows.net":
                raise DataError("Land-cover hosting changed; review it before downloading.")
            out.append(Asset(
                f"esa-cci-2020-{iid}-{band}", "landcover",
                f"landcover/esa-cci-2020/{safe_id}_{band}.tif", href, "tiff",
                "https://planetarycomputer.microsoft.com/dataset/esa-cci-lc",
                "ESA CCI/Copernicus C3S land cover, UCLouvain/Brockmann Consult; COG conversion hosted by Microsoft Planetary Computer; provider licences apply.",
                "2020 v2.1.1, 300 m classes plus processed-area mask; NOT 10 m WorldCover. Other quality bands are intentionally omitted.",
                pc_signed=True, item_id=iid, bbox=item.get("bbox")))
    return out, {"collection": collection, "item_count": len(items), "items": list(items.values()), "retrieved_at": now()}


_token_cache: tuple[float, str] | None = None


def signed_url(asset: Asset, refresh: bool = False) -> str:
    global _token_cache
    if not asset.pc_signed:
        return asset.url
    if refresh or not _token_cache or _token_cache[0] <= time.monotonic():
        j = get_json(PC_BASE + "/api/sas/v1/token/landcoverdata/esa-cci-lc")
        token = j.get("token")
        if not isinstance(token, str) or not token:
            raise DataError("Planetary Computer did not return a public read token.")
        token = token.lstrip("?")
        expiry = j.get("msft:expiry") or urllib.parse.parse_qs(token).get("se", [None])[0]
        ttl = 300.0
        if expiry:
            try:
                dt = datetime.fromisoformat(str(expiry).replace("Z", "+00:00"))
                if dt.tzinfo is None:
                    dt = dt.replace(tzinfo=timezone.utc)
                ttl = min(ttl, (dt - datetime.now(timezone.utc)).total_seconds() - 30)
            except ValueError:
                raise DataError("Cannot parse the public read token expiry.") from None
            if ttl <= 0:
                raise DataError("Public read token has expired; check the system clock and retry later.")
        _token_cache = (time.monotonic() + ttl, token)
    return asset.url + "?" + _token_cache[1]


def parse_range(header: str | None) -> tuple[int, int, int]:
    match = re.fullmatch(r"bytes (\d+)-(\d+)/(\d+)", header or "")
    if not match:
        raise DataError("Missing or invalid HTTP Content-Range.")
    start, end, total = map(int, match.groups())
    if not (0 <= start <= end < total):
        raise DataError("Invalid byte interval in HTTP Content-Range.")
    return start, end, total


def header_metadata(asset: Asset, response: Any, ranged: bool) -> None:
    h = response.headers
    if h.get("Content-Encoding", "identity").lower() not in ("identity", ""):
        raise DataError("Compressed HTTP transport prevents reliable byte accounting.")
    content_type = h.get("Content-Type", "").lower()
    if any(s in content_type for s in ("text/html", "application/json", "text/xml", "application/xml")):
        raise DataError("Provider returned a webpage/API error instead of the requested data file.")
    if ranged and response.status == 206:
        start, end, total = parse_range(h.get("Content-Range"))
        if (start, end) != (0, 0):
            raise DataError("Size probe returned an unexpected byte range.")
        asset.size = total
    elif response.status == 200:
        value = h.get("Content-Length")
        if value is None or not str(value).isdigit() or int(value) <= 0:
            raise DataError("Source does not report a usable file size; no blind download is allowed.")
        asset.size = int(value)
    else:
        raise DataError(f"Unexpected HTTP status {response.status} during size probe.")
    asset.etag = h.get("ETag")
    asset.last_modified = h.get("Last-Modified")


def probe(asset: Asset) -> None:
    url = signed_url(asset)
    try:
        with request(url, method="HEAD") as r:
            header_metadata(asset, r, False)
            return
    except DataError:
        pass
    # We never read the response body. Some servers ignore Range: close immediately.
    with request(url, headers={"Range": "bytes=0-0"}) as r:
        header_metadata(asset, r, True)


def nearest_existing(path: Path) -> Path:
    while not path.exists():
        if path.parent == path:
            raise DataError(f"No accessible drive for {path}.")
        path = path.parent
    return path


def volume_identity(path: Path) -> tuple[str, str]:
    """Recheck portable-drive identity rather than writing into a missing mount."""
    path = path.absolute()
    if os.name == "nt":
        drive = Path(path.anchor)
        if not drive.is_dir():
            raise DataError(f"Drive {drive} is not available.")
        volume = ctypes.create_unicode_buffer(32768)
        existing = nearest_existing(path)
        if not ctypes.windll.kernel32.GetVolumePathNameW(str(existing), volume, len(volume)):
            raise DataError(f"Cannot identify the Windows volume for {path}.")
        serial = ctypes.c_ulong()
        fs = ctypes.create_unicode_buffer(256)
        ok = ctypes.windll.kernel32.GetVolumeInformationW(
            volume.value, None, 0, ctypes.byref(serial), None, None, fs, len(fs))
        if not ok:
            raise DataError(f"Cannot read volume identity for {path}.")
        return f"windows:{volume.value.lower()}:{serial.value}", fs.value.upper()
    parts = path.parts
    if len(parts) > 2 and parts[1] == "mnt" and len(parts[2]) == 1:
        mount = Path("/mnt") / parts[2]
        if not os.path.ismount(mount):
            raise DataError(f"{mount} is not a mounted drive. Refusing fallback into WSL's local disk.")
    existing = nearest_existing(path)
    return f"posix:{os.stat(existing).st_dev}", "unknown"


def tree_bytes(path: Path) -> int:
    if not path.exists():
        return 0
    total = 0
    for base, dirs, files in os.walk(path, followlinks=False):
        if any((Path(base) / d).is_symlink() for d in dirs):
            raise DataError("Symlinked raw-data directories are not supported; use a direct storage path.")
        for name in files:
            p = Path(base) / name
            if p.is_symlink():
                raise DataError("Symlinked raw-data files are not supported.")
            total += p.stat().st_size
    return total


@dataclass
class Storage:
    root: Path
    reserve: int
    headroom: int
    raw_limit: int | None
    identity: str = ""
    store_id: str | None = None

    def check(self, extra: int = 0) -> int:
        identity, _ = volume_identity(self.root)
        if self.identity and self.identity != identity:
            raise DataError("Raw-data drive identity changed. Stopped without redirecting writes.")
        if self.store_id:
            marker = self.root / ".echelon-store.json"
            if not marker.is_file() or read_json(marker).get("store_id") != self.store_id:
                raise DataError("Raw-data store disappeared/changed. No replacement directory will be created.")
        free = shutil.disk_usage(nearest_existing(self.root)).free
        if free < self.reserve + self.headroom + extra:
            raise DataError(f"Insufficient space at {self.root}: {size_text(free)} free; need reserve/headroom plus {size_text(extra)}.")
        return free


def partial_paths(dest: Path) -> tuple[Path, Path]:
    return dest.with_name(dest.name + ".part"), dest.with_name(dest.name + ".part.json")


def load_manifest(root: Path) -> dict[str, Any]:
    p = root / "manifest.json"
    if not p.exists():
        return {"schema": 1, "assets": {}}
    j = read_json(p)
    if j.get("schema") != 1 or not isinstance(j.get("assets"), dict):
        raise DataError(f"Unrecognised manifest format at {p}.")
    return j


def local_cached(asset: Asset, root: Path, manifest: dict[str, Any]) -> bool:
    record = manifest["assets"].get(asset.key)
    path = asset.disk_path(root)
    if path.exists():
        receipt = path.with_name(path.name + ".receipt.json")
        if not record and receipt.exists():
            record = read_json(receipt)
            manifest["assets"][asset.key] = record
        if not record:
            raise DataError(f"Unmanaged existing file: {path}. Not overwritten or assumed correct.")
        original = record["asset"]
        if safe_url(original["url"]) != safe_url(asset.url) or original["relative_path"] != asset.relative_path:
            raise DataError(f"Source identity changed for {asset.key}. Review before replacing it.")
        if path.stat().st_size != record["bytes"]:
            raise DataError(f"Cached file size changed: {path}. Run verify; it will not be overwritten.")
        asset.size = record["bytes"]
        asset.etag = original.get("etag")
        asset.last_modified = original.get("last_modified")
        asset.cached = True
        return True
    return False


def pinned_checksums(asset: Asset) -> dict[str, str]:
    """Reviewed digests from the source catalogue, NOT hashes learned on download.

    MD5 is retained only for publisher-file integrity (e.g. the fixed GMTED
    record), not authentication. SHA-256 is also computed for every saved file.
    A changing HTTP timestamp cannot replace or update any of these pins.
    """
    pins = {}
    for field, width in (("expected_sha256", 64), ("expected_md5", 32)):
        value = getattr(asset, field)
        if value is not None:
            if not isinstance(value, str) or not re.fullmatch(r"[0-9a-f]{%d}" % width, value):
                raise DataError(f"Invalid pinned {field} for {asset.key}; refusing unchecked acquisition.")
            pins[field] = value
    return pins


def partial_credit(asset: Asset, root: Path) -> int:
    dest = asset.disk_path(root)
    part, side = partial_paths(dest)
    if not part.exists() or not side.exists():
        return 0
    j = read_json(side)
    n = part.stat().st_size
    identity_ok = (j.get("key") == asset.key and j.get("url") == safe_url(asset.url)
                   and j.get("size") == asset.size)
    if not identity_ok or n > (asset.size or 0):
        return 0
    pins = pinned_checksums(asset)
    # A changed reviewed checksum must not be hidden by a matching HTTP header.
    for field in ("expected_md5", "expected_sha256"):
        if field in j and j.get(field) != getattr(asset, field):
            return 0
    validator_ok = (
        (asset.etag and not asset.etag.startswith("W/") and j.get("etag") == asset.etag)
        or (not asset.etag and asset.last_modified and j.get("last_modified") == asset.last_modified)
        or (asset.etag and asset.etag.startswith("W/") and j.get("etag") == asset.etag
            and asset.last_modified and j.get("last_modified") == asset.last_modified)
    )
    # A pinned checksum permits a range transfer despite a drifting/missing
    # timestamp, but only for a sidecar which already records the SAME pin.
    # The assembled file is not installed until its full digest matches.
    checksum_ok = (bool(pins) and all(j.get(k) == v for k, v in pins.items())
                   and j.get("etag") == asset.etag)
    # Do not let checksum fallback mask an ETag conflict in an old partial.
    if j.get("etag") != asset.etag:
        return 0
    complete_without_validator = not asset.etag and not asset.last_modified and n == asset.size
    if validator_ok or checksum_ok or complete_without_validator:
        return n
    return 0


def remaining_bytes(assets: list[Asset], root: Path, restart: bool = False) -> int:
    return sum((a.size or 0) - (0 if restart else partial_credit(a, root)) for a in assets if not a.cached)


def validate_magic(path: Path, kind: str) -> None:
    with path.open("rb") as f:
        data = f.read(512)
    low = data.lstrip().lower()
    if low.startswith((b"<!doctype html", b"<html", b"<?xml", b"{\"error")):
        raise DataError(f"Downloaded an error/login document, not data: {path}.")
    if kind == "zip" and not data.startswith(b"PK\x03\x04"):
        raise DataError(f"Invalid ZIP signature: {path}.")
    if kind == "tiff" and data[:4] not in (b"II*\x00", b"MM\x00*", b"II+\x00", b"MM\x00+"):
        raise DataError(f"Invalid TIFF signature: {path}.")
    if kind == "netcdf" and not (data.startswith(b"\x89HDF\r\n\x1a\n") or data.startswith(b"CDF")):
        raise DataError(f"Invalid NetCDF/HDF5 signature: {path}.")
    if kind == "text" and b"\x00" in data:
        raise DataError(f"Expected text, not a binary response: {path}.")


def hash_file(path: Path, storage: Storage | None = None) -> tuple[str, str]:
    sha = hashlib.sha256()
    md5 = hashlib.md5(usedforsecurity=False)  # Publisher integrity check, not authentication.
    with path.open("rb") as f:
        while True:
            if storage:
                storage.check()
            block = f.read(8 * CHUNK)
            if not block:
                break
            sha.update(block)
            md5.update(block)
    return sha.hexdigest(), md5.hexdigest()


def validate_file(asset: Asset, path: Path, storage: Storage | None = None,
                  frozen_sha: str | None = None) -> dict[str, Any]:
    if path.stat().st_size != asset.size:
        raise DataError(f"File length mismatch: {path}.")
    validate_magic(path, asset.kind)
    sha, md5 = hash_file(path, storage)
    if (asset.expected_sha256 and sha != asset.expected_sha256) or (frozen_sha and sha != frozen_sha):
        raise DataError(f"SHA-256 mismatch: {path}. File retained, not installed.")
    if asset.expected_md5 and md5 != asset.expected_md5:
        raise DataError(f"Publisher MD5 mismatch: {path}. File retained, not installed.")
    result: dict[str, Any] = {"bytes": asset.size, "sha256": sha, "md5": md5}
    if asset.kind == "zip":
        try:
            with zipfile.ZipFile(path) as z:
                entries = z.infolist()
                if len(entries) > 300000:
                    raise DataError("ZIP contains an unexpectedly large number of entries.")
                total = 0
                for entry in entries:
                    normalized = entry.filename.replace("\\", "/")
                    if normalized.startswith("/") or ".." in normalized.split("/") or ":" in normalized:
                        raise DataError("Unsafe member path in downloaded ZIP; refusing it.")
                    total += entry.file_size
                result["zip_unpacked_file_bytes"] = total
                result["zip_member_count"] = len(entries)
        except zipfile.BadZipFile:
            raise DataError(f"Corrupt ZIP directory: {path}.") from None
    # ZIP CRC/decompression and full GIS semantic validation belong to later stages.
    return result


@dataclass
class TransferBudget:
    limit: int
    received: int = 0

    def charge(self, n: int) -> None:
        self.received += n
        if self.received > self.limit:
            raise DataError("Per-invocation data payload limit reached, including retry bytes. Partial file retained.")


def check_response(asset: Asset, response: Any, offset: int) -> dict[str, Any]:
    """Check the transport before reading the body; return receipt diagnostics.

    A valid, pre-existing publisher digest allows ONLY the Last-Modified check
    to be advisory. Length, byte ranges, any planned ETag and the eventual full
    checksum remain mandatory. Nothing here claims the body is verified yet.
    """
    h = response.headers
    pins = pinned_checksums(asset)
    if h.get("Content-Encoding", "identity").lower() not in ("identity", ""):
        raise DataError("Unexpected compressed transport.")
    content_type = h.get("Content-Type", "").lower()
    if any(t in content_type for t in ("text/html", "application/json", "text/xml", "application/xml")):
        raise DataError(f"{asset.key}: server returned a webpage/API error, not the requested data file.")
    if offset:
        if response.status != 206:
            raise DataError("Server cannot safely resume this partial file (or source changed). Rerun with --restart-partials to explicitly restart it.")
        start, end, total = parse_range(h.get("Content-Range"))
        if start != offset or total != asset.size or end != total - 1:
            raise DataError("Resume range does not match the planned file.")
    elif response.status != 200:
        raise DataError(f"Expected full response, received HTTP {response.status}.")
    length = h.get("Content-Length")
    if length is not None and (not length.isdigit() or int(length) != (asset.size or 0) - offset):
        raise DataError("File size changed after planning. Run plan again before downloading.")
    if asset.etag and h.get("ETag") != asset.etag:
        raise DataError(f"{asset.key}: ETag changed or disappeared after planning. "
                        f"Planned {asset.etag!r}; received {h.get('ETag')!r}. "
                        "Transfer stopped; no completed file was overwritten.")
    timestamp_differs = bool(not asset.etag and asset.last_modified
                             and h.get("Last-Modified") != asset.last_modified)
    if timestamp_differs:
        detail = (f"{asset.key}: Last-Modified changed or disappeared after planning. "
                  f"Planned {asset.last_modified!r}; received {h.get('Last-Modified')!r}.")
        if not pins:
            raise DataError(detail + " No pinned publisher checksum is available, so the transfer is stopped. "
                            "Do not disable integrity checks; review the source and rerun plan.")
        print("  NOTICE: " + detail)
        print("  Timestamp is advisory for this checksum-pinned file. "
              "The complete file must match its pinned digest before installation.")
    return {
        "observed_at": now(), "status": response.status, "offset": offset,
        "planned_etag": asset.etag, "received_etag": h.get("ETag"),
        "planned_last_modified": asset.last_modified,
        "received_last_modified": h.get("Last-Modified"),
        "content_length": length, "content_range": h.get("Content-Range"),
        "timestamp_difference_accepted_with_pin": timestamp_differs and bool(pins),
        "pinned_checksums": pins,
    }


def transfer_headers(asset: Asset, offset: int) -> dict[str, str]:
    """Do not send an unstable date precondition for a checksum-pinned source."""
    pins = pinned_checksums(asset)
    strong = asset.etag if asset.etag and not asset.etag.startswith("W/") else None
    h: dict[str, str] = {}
    if offset:
        h["Range"] = f"bytes={offset}-"
        if strong:
            h["If-Range"] = strong
        elif not pins and asset.last_modified:
            # Unlike If-Range, this conditional does not assert the timestamp
            # is a strong validator. Status/range/date are still checked.
            h["If-Unmodified-Since"] = asset.last_modified
        elif not pins:
            raise DataError("No pinned checksum or HTTP resume validator. "
                            "Use --restart-partials for an explicit fresh transfer.")
    elif strong:
        h["If-Match"] = strong
    elif asset.last_modified and not pins:
        h["If-Unmodified-Since"] = asset.last_modified
    return h


def download_one(asset: Asset, storage: Storage, budget: TransferBudget,
                 restart_partials: bool = False) -> dict[str, Any]:
    dest = asset.disk_path(storage.root)
    part, side = partial_paths(dest)
    storage.check()
    dest.parent.mkdir(parents=True, exist_ok=True)
    if dest.exists():
        raise DataError(f"Refusing to overwrite existing destination: {dest}.")
    if restart_partials and part.exists():
        # Explicit flag only removes downloader-owned partials, never final/raw files.
        if not side.exists() or read_json(side).get("key") != asset.key:
            raise DataError("Refusing to remove an unrecognised partial file.")
        part.unlink()
        side.unlink()
    if part.exists() and partial_credit(asset, storage.root) != part.stat().st_size:
        raise DataError(f"Partial source identity cannot be verified: {part}. Use --restart-partials after reviewing the plan.")
    if not part.exists() or part.stat().st_size == 0:
        save_json(side, {"key": asset.key, "url": safe_url(asset.url), "size": asset.size,
                         "etag": asset.etag, "last_modified": asset.last_modified,
                         "expected_md5": asset.expected_md5, "expected_sha256": asset.expected_sha256,
                         "created_at": now()})
    for attempt in range(3):
        offset = part.stat().st_size if part.exists() else 0
        if offset == asset.size:
            break
        if offset and partial_credit(asset, storage.root) != offset:
            raise DataError("Server provided no trustworthy resume validator. Use --restart-partials for an explicit fresh transfer.")
        h = transfer_headers(asset, offset)
        try:
            with request(signed_url(asset, refresh=bool(attempt)), headers=h) as r:
                observation = check_response(asset, r, offset)
                storage.check((asset.size or 0) - offset)
                sidecar = read_json(side)
                sidecar["last_response"] = observation
                save_json(side, sidecar)
                with part.open("ab" if offset else "wb") as f:
                    last_print = time.monotonic()
                    last_check = 0
                    received = offset
                    while received < (asset.size or 0):
                        if received - last_check >= 16 * CHUNK or received == offset:
                            storage.check(CHUNK)
                            last_check = received
                        n = min(CHUNK, (asset.size or 0) - received, budget.limit - budget.received)
                        if n <= 0:
                            raise DataError("Transfer budget exhausted. Partial download retained.")
                        try:
                            data = r.read(n)
                        except http.client.IncompleteRead as exc:
                            data = exc.partial
                            if data:
                                budget.charge(len(data))
                                f.write(data)
                            raise TransientError("Server interrupted the body; saved partial bytes.") from None
                        if not data:
                            raise TransientError("Transfer ended early; saved partial bytes.")
                        budget.charge(len(data))
                        f.write(data)
                        received += len(data)
                        if time.monotonic() - last_print >= 2:
                            print(f"\r  {received / GB:.3f}/{(asset.size or 0) / GB:.3f} GB", end="", flush=True)
                            last_print = time.monotonic()
                    f.flush()
                    os.fsync(f.fileno())
                    # Length is already enforced. Extra bytes indicate a broken source.
                    extra = r.read(1)
                    if extra:
                        budget.charge(1)
                        raise DataError("Server sent data beyond the declared file length.")
            print()
            break
        except (TransientError, TimeoutError, ConnectionError, http.client.HTTPException) as exc:
            print(f"\n  Interrupted: {exc}")
            if attempt == 2:
                raise DataError("Transfer failed after three attempts. Rerun the same command to resume.") from None
            time.sleep(2 ** (attempt + 1))
    print("  Checking file signature, length and hashes...")
    result = validate_file(asset, part, storage)
    result.update({"asset": asset.record(), "downloaded_at": now(),
                   "last_response": read_json(side).get("last_response")})
    storage.check()
    save_json(dest.with_name(dest.name + ".receipt.json"), result)
    storage.check()
    os.replace(part, dest)
    if side.exists():
        side.unlink()
    print(f"  Saved and verified: {dest.name} ({size_text(asset.size or 0)})")
    return result


def default_repo() -> str:
    """Follow the checkout, not a fixed drive letter. --repo is an explicit override."""
    here = Path(__file__).resolve().parent
    for start in (here, Path.cwd().resolve()):
        for candidate in (start, *start.parents):
            if (candidate / "Cargo.toml").is_file():
                return str(candidate)
    if here.name == "map-generation":
        return str(here.parent)
    return str(Path.cwd().resolve())


def inside_repo(repo: Path, path: Path) -> Path:
    """Require physical repo containment and the same underlying volume.

    A junction/symlink to another drive is not repository-only storage. Never
    silently follow it or fall back to another drive when space is insufficient.
    """
    repo = repo.resolve()
    path = path.resolve()
    if path != repo and repo not in path.parents:
        raise DataError(f"Repository-only mode: {path} is outside {repo}.")
    if volume_identity(path)[0] != volume_identity(repo)[0]:
        raise DataError(f"Repository-only mode: {path} is on a different volume.")
    return path


def store_pointer(repo: Path) -> tuple[dict[str, Any] | None, Path]:
    path = inside_repo(repo, repo / "map-generation" / "raw-data-location.local.json")
    pointer = read_json(path) if path.exists() else None
    if pointer and pointer.get("storage") != "repo":
        raise DataError(
            "A previous downloader pinned an EXTERNAL raw-data store. This release "
            "does not read or write external stores or silently copy them. See "
            "README.md, 'Migrating from the external-drive version'. No files were moved."
        )
    return pointer, path


def select_groups(value: str | None) -> set[str]:
    if not value:
        return set(GROUPS)
    selected = set(value.split(","))
    if not selected or not selected <= GROUPS:
        raise DataError("--only must be a comma-separated selection from: " + ", ".join(sorted(GROUPS)))
    return selected


def build_catalog(args, pointer: dict[str, Any] | None) -> tuple[list[Asset], dict[str, Any] | None]:
    selected = select_groups(args.only)
    assets = [a for a in static_assets(args.elevation_arcsec) if a.group in selected]
    snapshot = None
    if "landcover" in selected:
        # Reuse the frozen global item list after first fetch. No rolling tile swap.
        existing = (Path(args.repo).resolve() / "map-generation" / "data" / "raw" /
                    "landcover-catalogue.json") if pointer else None
        if existing and existing.exists():
            saved = read_json(existing)
            if saved.get("schema") != 1:
                raise DataError("Unknown frozen land-cover catalogue schema.")
            lc = [Asset(**a) for a in saved["assets"]]
            snapshot = saved["metadata"]
            for item in snapshot.get("items", []):
                validate_landcover_version(item)
        else:
            print("Discovering all 2020 land-cover tiles and their processed-area masks...")
            lc, snapshot = landcover_assets()
        assets.extend(lc)
    keys = [a.key for a in assets]
    paths = [a.relative_path for a in assets]
    if len(set(keys)) != len(keys) or len(set(paths)) != len(paths):
        raise DataError("Duplicate source identity or path in catalogue.")
    return assets, snapshot


def candidates(args, pointer: dict[str, Any] | None) -> list[Storage]:
    """Exactly one destination: <repo>/map-generation/data/raw."""
    repo = Path(args.repo).resolve()
    root = inside_repo(repo, repo / "map-generation" / "data" / "raw")
    st = Storage(root, int(args.repo_reserve_gb * GB), int(args.headroom_gb * GB),
                 int(args.repo_max_gb * GB))
    if pointer:
        if pointer.get("schema") not in (1, 2) or pointer.get("storage") != "repo":
            raise DataError("Unsupported/external saved store. See README migration instructions.")
        saved = pointer.get("raw_root")
        saved_path = Path(saved) if isinstance(saved, str) else None
        if saved_path is None:
            raise DataError("Saved raw-data location is missing.")
        configured = (repo / saved_path).resolve() if not saved_path.is_absolute() else saved_path.resolve()
        if configured != root:
            raise DataError("Saved raw-data location differs from this checkout. "
                            "No data was copied. See README relocation instructions.")
        st.store_id = pointer.get("store_id")
        st.identity = pointer.get("volume_identity", "")
        if not st.store_id or not st.identity:
            raise DataError("Saved store has no valid identity. Do not delete manifests to bypass this check.")
        st.check()
    return [st]


def prepare(args) -> tuple[list[Asset], Storage, dict[str, Any], dict[str, Any] | None, dict[str, Any]]:
    repo = Path(args.repo).resolve()
    pointer, _ = store_pointer(repo)
    st = candidates(args, pointer)[0]
    assets, lc_metadata = build_catalog(args, pointer)
    cached_manifest = load_manifest(st.root) if pointer else {"schema": 1, "assets": {}}
    errors: list[str] = []
    for i, a in enumerate(assets, 1):
        try:
            if pointer and local_cached(a, st.root, cached_manifest):
                print(f"[{i}/{len(assets)}] cached  {a.key}: {size_text(a.size or 0)}")
            else:
                probe(a)
                print(f"[{i}/{len(assets)}] size    {a.key}: {size_text(a.size or 0)}")
        except DataError as exc:
            a.error = str(exc)
            errors.append(f"{a.key}: {exc}")
            print(f"[{i}/{len(assets)}] UNKNOWN {a.key}: {exc}")
    known_total = sum(a.size or 0 for a in assets if not a.error)
    complete = not errors and all(a.size is not None for a in assets)
    free: int | None = None
    remaining: int | None = None
    footprint: int | None = None
    existing_bytes: int | None = None
    try:
        identity, fs = volume_identity(st.root)
        st.identity = st.identity or identity
        free = shutil.disk_usage(nearest_existing(st.root)).free
        st.check()
        if fs == "FAT32" and any((a.size or 0) >= 2**32 for a in assets):
            raise DataError("Selected file exceeds FAT32's file limit. No drive will be formatted.")
        if not pointer and st.root.exists():
            contents = [p for p in st.root.iterdir() if p.name not in (".gitignore", ".gitkeep")]
            if contents:
                raise DataError(f"Existing unlinked raw store at {st.root}; refusing to adopt or overwrite it. "
                                "Restore its location file, or follow README migration instructions.")
        existing_bytes = tree_bytes(st.root)
        if complete:
            remaining = remaining_bytes(assets, st.root, args.restart_partials)
            footprint = existing_bytes + remaining
            # Metadata and receipts need a small bounded allowance as well as payload.
            if st.raw_limit is not None and footprint + 25 * CHUNK > st.raw_limit:
                errors.append(f"Raw-store cap {size_text(st.raw_limit)} would be exceeded; "
                              "change --repo-max-gb explicitly after reviewing the size plan.")
            if remaining > int(args.max_download_gb * GB):
                errors.append(f"Needs {size_text(remaining)} additional download; limit "
                              f"{args.max_download_gb:g} GB. No automatic increase.")
            st.check(remaining)
    except (DataError, OSError) as exc:
        errors.append(str(exc))
    print("\nSOURCE TOTALS (download-file bytes; extraction and GIS workspace NOT included)")
    for group in sorted({a.group for a in assets}):
        members = [a for a in assets if a.group == group]
        subtotal = sum(a.size or 0 for a in members if not a.error)
        suffix = " + UNKNOWN FILES" if any(a.error or a.size is None for a in members) else ""
        print(f"  {group:14} {size_text(subtotal)}{suffix}")
    label = "ALL SELECTED" if complete else "KNOWN SUBTOTAL"
    print(f"  {label:14} {size_text(known_total)}")
    print(f"\nRepository-only location: {st.root}")
    if remaining is not None:
        print(f"Additional download / allocation: {size_text(remaining)}")
    if free is not None:
        print(f"Currently free: {size_text(free)}")
        if remaining is not None:
            print(f"Projected free after payload: {size_text(free - remaining)}")
    print(f"Protected reserve: {size_text(st.reserve)} + {size_text(st.headroom)} headroom")
    print(f"Raw-store limit: {size_text(st.raw_limit or 0)}; transfer limit: {args.max_download_gb:g} GB/run")
    print("Limits are NOT dataset-size estimates. No archives are extracted; no F: or other-drive fallback.")
    print("DOWNLOAD BLOCKED" if errors else "READY: selected payload fits the configured limits.")
    report = {
        "schema": 2, "downloader_version": __version__, "created_at": now(),
        "selected_groups": sorted(select_groups(args.only)), "elevation_arcsec": args.elevation_arcsec,
        "raw_root": str(st.root), "storage_mode": "repo-only",
        "all_selected_source_bytes": known_total if complete else None,
        "known_source_bytes": known_total, "additional_bytes": remaining,
        "existing_raw_store_bytes": existing_bytes, "projected_raw_store_bytes": footprint,
        "free_bytes": free, "reserve_bytes": st.reserve, "headroom_bytes": st.headroom,
        "raw_store_limit_bytes": st.raw_limit, "transfer_limit_bytes": int(args.max_download_gb * GB),
        "ready": not errors, "errors": errors, "metadata_response_bytes": _metadata_received,
        "assets": [a.record() for a in assets], "metadata_only": args.command == "plan",
        "scope_note": "Packed/source-file bytes only. Full GIS working storage is not yet measured."
    }
    return assets, st, cached_manifest, lc_metadata, report


@contextlib.contextmanager
def operation_lock(repo: Path) -> Iterator[None]:
    folder = inside_repo(repo, repo / "map-generation")
    folder.mkdir(parents=True, exist_ok=True)
    lock = inside_repo(repo, folder / ".raw-download.lock")
    try:
        f = lock.open("x", encoding="utf-8")
    except FileExistsError:
        raise DataError(f"Another operation, or an interrupted old run, holds {lock}. Check no downloader is running before removing this small lock file.") from None
    try:
        with f:
            json.dump({"pid": os.getpid(), "created_at": now()}, f)
        yield
    finally:
        with contextlib.suppress(OSError):
            lock.unlink()


def initialise_store(args, st: Storage) -> None:
    pointer_path = Path(args.repo).resolve() / "map-generation" / "raw-data-location.local.json"
    if pointer_path.exists():
        return
    st.check()
    st.root.mkdir(parents=True, exist_ok=True)
    st.store_id = str(uuid.uuid4())
    save_json(st.root / ".echelon-store.json", {"schema": 1, "store_id": st.store_id,
                                              "volume_identity": st.identity, "created_at": now()})
    # Nested ignore prevents newly downloaded files from entering Git history.
    ignore = st.root / ".gitignore"
    existing = ignore.read_text(encoding="utf-8") if ignore.exists() else ""
    rule = "\n# Echelon generated bulk map-data store; keep out of Git.\n*\n!.gitignore\n"
    if "# Echelon generated bulk map-data store; keep out of Git." not in existing:
        ignore.write_text(existing + rule, encoding="utf-8")
    save_json(pointer_path, {"schema": 2, "storage": "repo", "raw_root": "map-generation/data/raw",
                             "store_id": st.store_id, "volume_identity": st.identity})
    st.check()


def verify_store(args) -> int:
    repo = Path(args.repo).resolve()
    pointer, pointer_path = store_pointer(repo)
    if not pointer:
        raise DataError("No saved raw-data store. Run plan, then fetch first.")
    st = candidates(args, pointer)[0]
    manifest = load_manifest(st.root)
    selected = select_groups(args.only)
    count = 0
    errors = []
    unpacked = 0
    archive_bytes = 0
    for key, rec in sorted(manifest["assets"].items()):
        asset = Asset(**rec["asset"])
        if asset.group not in selected:
            continue
        try:
            st.check()
            print("Verifying " + key)
            info = validate_file(asset, asset.disk_path(st.root), st, frozen_sha=rec["sha256"])
            count += 1
            if asset.kind == "zip":
                unpacked += info.get("zip_unpacked_file_bytes", 0)
                archive_bytes += info["bytes"]
        except (DataError, OSError) as exc:
            errors.append(f"{key}: {exc}")
    print(f"\n{count} cached files passed signature/size/hash checks.")
    print(f"ZIP archives: {size_text(archive_bytes)} packed; {size_text(unpacked)} summed member-file sizes.")
    print("ZIP member sizes are not uncompressed raster RAM requirements or total GIS workspace requirements.")
    if errors:
        raise DataError("Verification failures:\n" + "\n".join(errors))
    if count == 0:
        raise DataError("Nothing to verify yet: no completed files for the requested groups. "
                        "A successful plan is a size check, not a download. "
                        "Run fetch and wait for 'Selected acquisition complete', then run verify.")
    print("Verification covers files already recorded, not proof that every source group was acquired.")
    return 0


def show_status(args) -> int:
    """Inspect only this repository and its recorded data; no network requests."""
    repo = Path(args.repo).resolve()
    pointer, _ = store_pointer(repo)
    st = candidates(args, pointer)[0]
    free = shutil.disk_usage(nearest_existing(st.root)).free
    print(f"Echelon map downloader {__version__}; repository-only storage")
    print(f"Repository: {repo}")
    print(f"Raw data:   {st.root}")
    print(f"Drive free: {size_text(free)}")
    print(f"Current raw store: {size_text(tree_bytes(st.root))}")
    print(f"Keep free: {size_text(st.reserve + st.headroom)} (reserve + headroom)")
    print(f"Raw-store cap: {size_text(st.raw_limit or 0)}")
    if pointer:
        manifest = load_manifest(st.root)
        print(f"Recorded completed files: {len(manifest['assets'])}")
    else:
        print("No downloader store is pinned yet.")
    print("No network requests made. Use plan to measure selected source sizes; verify checks cached hashes.")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("plan", "fetch", "verify", "status"), nargs="?", default="plan")
    parser.add_argument("--version", action="version", version=f"Echelon raw downloader {__version__}")
    parser.add_argument("--repo", default=default_repo(), help="Repository root; auto-detected from script/Cargo.toml.")
    parser.add_argument("--storage", choices=("repo", "auto"), default="repo",
                        help="Compatibility option. Both values mean repo-only; external storage is removed.")
    parser.add_argument("--elevation-arcsec", type=int, choices=(15, 30), default=15)
    parser.add_argument("--only", help="Comma-separated source groups; explicitly creates only a partial collection.")
    parser.add_argument("--max-download-gb", type=float, default=10.0, help="Additional file payload per invocation, including retries (default: 10 decimal GB).")
    parser.add_argument("--repo-max-gb", type=float, default=10.0, help="Total raw-store cap, not a size estimate (default: 10 GB).")
    parser.add_argument("--repo-reserve-gb", type=float, default=20.0)
    parser.add_argument("--headroom-gb", type=float, default=2.0)
    parser.add_argument("--report", help="Optional plan path inside this repo; relative paths are relative to repo root.")
    parser.add_argument("--restart-partials", action="store_true", help="Explicitly remove downloader-owned partials and restart them. Never deletes completed files.")
    parser.add_argument("--yes", action="store_true", help="Approve fetch without interactive confirmation, after reviewing licences and size plan.")
    args = parser.parse_args(argv)
    global _metadata_received
    _metadata_received = 0
    try:
        for name in ("max_download_gb", "repo_max_gb", "repo_reserve_gb", "headroom_gb"):
            if not math.isfinite(getattr(args, name)) or getattr(args, name) < 0:
                raise DataError("Storage and transfer limits must be finite non-negative numbers.")
        if args.max_download_gb <= 0 or args.repo_max_gb <= 0:
            raise DataError("Download and raw-store limits must be greater than zero.")
        if os.name != "nt" and re.match(r"^[A-Za-z]:", args.repo):
            raise DataError("Under WSL use /mnt/e/Project-Echelon (or its actual mount), not a Windows path string.")
        repo = Path(args.repo).resolve()
        if not repo.is_dir():
            raise DataError(f"Repository not found: {repo}")
        volume_identity(repo)
        with operation_lock(repo):
            if args.command == "status":
                return show_status(args)
            if args.command == "verify":
                return verify_store(args)
            assets, st, manifest, lc_metadata, report = prepare(args)
            report_path = Path(args.report) if args.report else repo / "map-generation" / "raw-data-plan.local.json"
            if not report_path.is_absolute():
                report_path = repo / report_path
            report_path = inside_repo(repo, report_path)
            # Even small metadata output is never silently redirected to a missing drive.
            volume_identity(report_path)
            if shutil.disk_usage(nearest_existing(report_path)).free < 30 * CHUNK:
                raise DataError("Insufficient space even for metadata report.")
            save_json(report_path, report)
            print(f"\nPlan saved: {report_path}")
            if not report["ready"]:
                raise DataError("Plan is blocked; no bulk dataset transfer started.\n" +
                                "\n".join(report["errors"]))
            if args.command == "plan":
                print("PLAN ONLY: no raw dataset payload was downloaded. HEAD/range probes and small catalogue responses were requested.")
                return 0
            if not args.yes:
                print("\nReview the source/attribution entries in the plan and README before downloading.")
                answer = input("Download these selected sources to this location? Type DOWNLOAD: ").strip()
                if answer != "DOWNLOAD":
                    print("Cancelled. No bulk data downloaded.")
                    return 0
            st.check(remaining_bytes(assets, st.root, args.restart_partials))
            initialise_store(args, st)
            if lc_metadata:
                lc_path = st.root / "landcover-catalogue.json"
                if not lc_path.exists():
                    st.check()
                    snapshot = {"schema": 1, "assets": [a.record() for a in assets if a.group == "landcover"], "metadata": lc_metadata}
                    if len(json.dumps(snapshot).encode("utf-8")) > 20 * CHUNK:
                        raise DataError("Unexpectedly large metadata snapshot; refusing extra unplanned storage.")
                    save_json(lc_path, snapshot)
            budget = TransferBudget(int(args.max_download_gb * GB))
            for i, asset in enumerate(assets, 1):
                print(f"\n[{i}/{len(assets)}] {asset.key}")
                st.check()
                if asset.cached:
                    rec = manifest["assets"][asset.key]
                    validate_file(asset, asset.disk_path(st.root), st, frozen_sha=rec["sha256"])
                    print("  Reused verified cached file; no download.")
                else:
                    rec = download_one(asset, st, budget, args.restart_partials)
                    manifest["assets"][asset.key] = rec
                manifest["downloader_version"] = __version__
                manifest["updated_at"] = now()
                st.check()
                save_json(st.root / "manifest.json", manifest)
            manifest["last_completed_selection"] = {
                "groups": sorted(select_groups(args.only)), "elevation_arcsec": args.elevation_arcsec,
                "completed_at": now(), "asset_keys": [a.key for a in assets]}
            st.check()
            save_json(st.root / "manifest.json", manifest)
            print(f"\nSelected acquisition complete. New data payload: {size_text(budget.received)}")
            print(f"Shared source store: {st.root}")
            print("Archives remain packed. No map was generated and population has not been scaled.")
            return 0
    except KeyboardInterrupt:
        print("\nStopped. Downloader-owned partial files were retained for a safe resume.", file=sys.stderr)
        return 130
    except (DataError, OSError, EOFError) as exc:
        print(f"\nSTOPPED: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    if sys.version_info < (3, 10):
        raise SystemExit("Python 3.10 or newer is required.")
    raise SystemExit(main())
