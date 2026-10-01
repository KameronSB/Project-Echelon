"""Read-only registration audit of frozen V3 named places and their source geometry.

No generation, downloads or source writes occur. Direct spherical-Mercator
equations and analytic hex containment independently check the production
PyProj/Shapely assignment. Screen coordinates come from the app's opt-in probe,
not from a duplicated camera implementation in this script.
"""
from __future__ import annotations

import argparse
import csv
import hashlib
import html
import io
import json
import math
from pathlib import Path
import zipfile

from pyproj import Transformer
import shapely
from shapely.geometry import Point

from ech_mapgen.candidate_build import Budget, ROOT, RAW, inside, load_config, tree_bytes
from ech_mapgen.candidate_grid import grid_crs, polygons_in, projected_polygon, read_grid
from ech_mapgen.candidate_places import read_named_lakes
from ech_mapgen.candidate_population import assign_settlements

CONTROLS = {
    3165524: ("Turin", 7.68682, 45.07049, 9614413),
    3173435: ("Milan", 9.18951, 45.46427, 9654050),
    3182164: ("Bergamo", 9.66721, 45.69601, 9678817),
    3181554: ("Brescia", 10.21472, 45.53558, 9663968),
    3176219: ("Genoa", 8.94439, 44.40478, 9540151),
    3172189: ("Novara", 8.62118, 45.44694, 9654042),
    3178229: ("Como", 9.08320, 45.80819, 9693664),
    3171457: ("Parma", 10.32618, 44.79935, 9579786),
    3164699: ("Varese", 8.82511, 45.82058, 9693661),
}
OUTSIDE_IDS = {3164527, 3164603}  # Verona and Venice settlement IDs, not provinces.


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def direct_project(grid, lon, lat):
    """Analytic spherical Mercator; independent of the production CRS library."""
    radius = grid["earth_radius_m"] * math.cos(math.radians(grid["true_scale_latitude_deg"]))
    return (radius * math.radians(lon),
            radius * math.log(math.tan(math.pi / 4 + math.radians(lat) / 2)))


def analytic_center(grid, row, col):
    side = grid["projected_micro_side_m"]
    return (grid["origin_x_m"] + math.sqrt(3) * side * (col + .5 * (row % 2)),
            grid["origin_y_m"] + 1.5 * side * row)


def analytic_contains(grid, cell, point, tolerance_m=1e-7):
    """Closed regular pointy hex, including boundaries; no polygon-library call."""
    cx, cy = analytic_center(grid, cell["row"], cell["col"])
    dx, dy = abs(point[0] - cx), abs(point[1] - cy)
    side = grid["projected_micro_side_m"]
    return (dx <= math.sqrt(3) * side / 2 + tolerance_m
            and dy + dx / math.sqrt(3) <= side + tolerance_m)


def containing_id(grid, cells, point):
    # Audit-time only, intentionally independent of STRtree and inverse rounding.
    matches = [c["global_id"] for c in cells if analytic_contains(grid, c, point)]
    return min(matches) if matches else None


def local_coordinate(row, col, origin_row=1939, origin_col=2604):
    """Expected unchanged authoritative Rust coordinates, with Euclidean division."""
    return row - origin_row, -(col + (row + 1) // 2) + origin_col + (origin_row + 1) // 2


def raw_records(path, identities):
    result = {}
    with zipfile.ZipFile(path) as archive:
        with io.TextIOWrapper(archive.open("cities500.txt"), encoding="utf-8") as rows:
            for row in rows:
                fields = row.rstrip("\n").split("\t")
                if len(fields) != 19:
                    raise ValueError("Unexpected frozen GeoNames schema")
                identity = int(fields[0])
                if identity not in identities:
                    continue
                if identity in result:
                    raise ValueError("Duplicate source identity")
                result[identity] = dict(geoname_id=identity, name=fields[1], ascii_name=fields[2],
                    alternate_names=sorted(set(fields[3].split(",")) - {""}),
                    longitude=float(fields[5]), latitude=float(fields[4]),
                    feature_class=fields[6], feature_code=fields[7], country_code=fields[8],
                    source_population_for_label_rank=int(fields[14]),
                    source_row_sha256=hashlib.sha256(row.encode("utf-8")).hexdigest())
    if set(result) != identities:
        raise ValueError(f"Missing requested frozen settlement IDs: {identities - result.keys()}")
    return result


def audit(directory, config, budget):
    grid, cells, unused = read_grid(directory)
    by_cell = {c["global_id"]: c for c in cells}
    population = json.loads((directory / "candidate-data.json").read_text(encoding="utf-8"))
    places = json.loads((directory / "candidate-places.json").read_text(encoding="utf-8"))
    provenance = json.loads((directory / "candidate-sources.json").read_text(encoding="utf-8"))
    manifest = json.loads((RAW / "manifest.json").read_text(encoding="utf-8"))
    source_hashes = {}
    for key in ("geonames-cities500", "gshhg-2.3.7"):
        entry = provenance["source_files"][key]
        path = inside(RAW / entry["relative_path"], RAW)
        actual = sha256(path)
        if actual != entry["sha256"]:
            raise ValueError(f"Frozen source hash mismatch: {key}")
        source_hashes[key] = dict(path=str(path.relative_to(ROOT)), sha256=actual)
    source_ids = {p["geoname_id"] for p in places["cities"]} | OUTSIDE_IDS
    source = raw_records(RAW / provenance["source_files"]["geonames-cities500"]["relative_path"], source_ids)
    settlements = {p["geoname_id"]: p for p in population["settlements"]}
    reloaded = {p["geoname_id"]: p for p in assign_settlements(cells, grid, RAW, manifest)}
    if reloaded != settlements:
        raise ValueError("Reassigned frozen settlements differ from exported cached population records")
    forward = Transformer.from_crs("EPSG:4326", grid_crs(grid), always_xy=True)
    city_exports = {p["geoname_id"]: p for p in places["cities"]}
    records = []
    for identity, raw in sorted(source.items()):
        projected = direct_project(grid, raw["longitude"], raw["latitude"])
        production_projected = forward.transform(raw["longitude"], raw["latitude"])
        assigned = containing_id(grid, cells, projected)
        exported = city_exports.get(identity)
        cached = settlements.get(identity)
        if raw["feature_class"] != "P":
            raise ValueError("Control identity is not a settlement")
        if cached and any(cached[key] != raw[key] for key in cached if key in raw):
            raise ValueError("Frozen source fields changed in cached settlement")
        if identity in CONTROLS:
            name, lon, lat, expected_id = CONTROLS[identity]
            if (raw["name"], raw["longitude"], raw["latitude"], assigned) != (name, lon, lat, expected_id):
                raise ValueError("Known independent geographic control failed")
        if cached and cached["global_id"] != assigned:
            raise ValueError("Independent geographic containing hex disagrees with Python export")
        if exported and exported["anchor_global_id"] != assigned:
            raise ValueError("Named city anchor differs from settlement containing cell")
        if identity in OUTSIDE_IDS and (assigned is not None or cached or exported):
            raise ValueError("Out-of-crop control was clamped onto a boundary hex")
        cell = by_cell.get(assigned)
        center = (cell["center_x_m"], cell["center_y_m"]) if cell else None
        q, r = local_coordinate(cell["row"], cell["col"]) if cell else (None, None)
        records.append(dict(id=f"geonames:{identity}", kind="city", name=raw["name"],
            source=raw, source_lon=raw["longitude"], source_lat=raw["latitude"],
            projected_x_m=projected[0], projected_y_m=projected[1],
            projection_error_m=math.dist(projected, production_projected),
            containing_global_id=assigned, geographic_containment=assigned is not None,
            cached_settlement_global_id=cached["global_id"] if cached else None,
            export_anchor_global_id=exported["anchor_global_id"] if exported else None,
            exported_record=exported, row=cell["row"] if cell else None,
            col=cell["col"] if cell else None, local_q=q, local_r=r,
            anchor_x_m=center[0] if center else None, anchor_y_m=center[1] if center else None,
            deliberate_hex_center_displacement_m=math.dist(projected, center) if center else None,
            anchor_rule="containing source-point hex centre; lowest global ID at shared boundary",
            data_visibility_reason="eligible_named_city" if exported else "outside_loaded_footprint"))
    geographic = polygons_in(cells, grid, "EPSG:4326", config["geometry_segment_max_m"])
    domain = shapely.union_all(geographic)
    raw_lakes, lake_report = read_named_lakes(RAW, manifest, domain, config["places"], budget.check)
    lake_by_id = {p["id"]: p for p in raw_lakes}
    overrides = {f'gshhg:2.3.7:L2:{p["gshhg_id"]}': p for p in config["places"]["lake_name_overrides"]}
    for exported in places["lakes"]:
        identity = exported["id"]
        lake, override = lake_by_id[identity], overrides[identity]
        cell = by_cell[exported["anchor_global_id"]]
        point = Point(cell["longitude"], cell["latitude"])
        representative = lake["geometry"].representative_point()
        projected = direct_project(grid, representative.x, representative.y)
        exported_point = Point(exported.get("anchor_lonlat", [cell["longitude"], cell["latitude"]]))
        exported_projected = direct_project(grid, exported_point.x, exported_point.y)
        if "anchor_lonlat" in exported:
            if not lake["geometry"].contains(exported_point):
                raise ValueError("Exported lake geographic label anchor is outside named water")
            if containing_id(grid, cells, exported_projected) != cell["global_id"]:
                raise ValueError("Exported lake geographic label anchor left its stable cell")
        q, r = local_coordinate(cell["row"], cell["col"])
        records.append(dict(id=identity, kind="lake", name=exported["name"],
            source=dict(gshhg_id=override["gshhg_id"], evidence_point_lonlat=override["evidence_point_lonlat"],
                clipped_geometry_type=lake["geometry"].geom_type, source_reference=override["source_reference"]),
            source_lon=representative.x, source_lat=representative.y,
            projected_x_m=projected[0], projected_y_m=projected[1], projection_error_m=0.0,
            containing_global_id=containing_id(grid, cells, projected),
            geographic_containment=lake["geometry"].covers(representative),
            export_anchor_global_id=cell["global_id"], exported_record=exported,
            export_anchor_lonlat=[exported_point.x, exported_point.y],
            anchor_center_inside_named_lake=lake["geometry"].covers(point),
            geographic_anchor_inside_named_lake=lake["geometry"].contains(exported_point),
            row=cell["row"], col=cell["col"], local_q=q, local_r=r,
            anchor_x_m=exported_projected[0], anchor_y_m=exported_projected[1],
            deliberate_hex_center_displacement_m=(None if "anchor_lonlat" in exported else
                math.dist(projected, (cell["center_x_m"], cell["center_y_m"]))),
            interior_anchor_offset_from_cell_center_m=math.dist(exported_projected, (cell["center_x_m"], cell["center_y_m"])),
            anchor_rule=exported.get("anchor_policy", "legacy maximum water-portion cell centre"),
            data_visibility_reason="eligible_named_lake"))
    report = dict(schema_version=1, asset_directory=str(directory.relative_to(ROOT)),
        asset_sha256={p.name: sha256(p) for p in sorted(directory.iterdir()) if p.is_file()},
        source_sha256=source_hashes, grid=grid,
        independent_evidence="direct spherical-Mercator equations, analytic half-plane hex containment, fixed frozen settlement controls",
        coordinate_conventions=dict(source="longitude, latitude in degrees; GeoNames fields 5,4 (zero based)",
            projection="spherical Mercator metres, east +X / north +Y; PROJ always_xy",
            grid="global pointy odd-r; row increases north; col increases east; source side preserved",
            runtime="local q=row-1939; r=-(col+floor((row+1)/2))+2604+floor(1940/2)",
            presentation="actual Rust world/screen traces belong to the app probe; this report does not assume a camera"),
        frozen_settlements_reassigned=len(reloaded), city_count=len(places["cities"]),
        lake_count=len(places["lakes"]), lake_identity_report=lake_report, records=records)
    return report, cells, raw_lakes


def preview(report, cells, lakes):
    """North-up/east-right projected preview with raw points and raw lake geometry."""
    grid = report["grid"]
    polygons = [projected_polygon(c, grid) for c in cells]
    minx, miny, maxx, maxy = shapely.union_all(polygons).bounds
    width, height, margin = 1400, 1100, 65
    scale = min((width - 2 * margin) / (maxx - minx), (height - 2 * margin) / (maxy - miny))
    def xy(x, y):
        return margin + (x - minx) * scale, height - margin - (y - miny) * scale
    def points(coordinates):
        return " ".join(f"{x:.2f},{y:.2f}" for x, y in (xy(*p) for p in coordinates))
    out = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">',
        '<rect width="100%" height="100%" fill="#f7f5ec"/>',
        '<text x="35" y="28" font-family="sans-serif" font-size="20">Project Echelon V3 — independent raw-source registration</text>',
        '<text x="35" y="49" font-family="sans-serif" font-size="12">North up; east right. Red cities: frozen GeoNames points. Black rings: exported anchors. Blue: raw named GSHHG polygons.</text>']
    for cell, polygon in zip(cells, polygons):
        elevation = cell["elev_mean_m"]
        color = "#d6e6be" if elevation < 400 else "#cdc8ae" if elevation < 1200 else "#b6b1aa"
        if cell["special_surface_id"] == 1:
            color = "#aacddb"
        out.append(f'<polygon points="{points(polygon.exterior.coords)}" fill="{color}" stroke="#777" stroke-width=".25"/>')
    for lake in lakes:
        geometries = list(lake["geometry"].geoms) if lake["geometry"].geom_type == "MultiPolygon" else [lake["geometry"]]
        for polygon in geometries:
            rings = [polygon.exterior, *polygon.interiors]
            path = " ".join("M " + points([direct_project(grid, x, y) for x, y in ring.coords]) + " Z" for ring in rings)
            out.append(f'<path d="{path}" fill="#267cad" fill-rule="evenodd" stroke="#145173" stroke-width=".7"/>')
    for record in report["records"]:
        if record["export_anchor_global_id"] is None:
            continue
        x, y = xy(record["projected_x_m"], record["projected_y_m"])
        cx, cy = xy(record["anchor_x_m"], record["anchor_y_m"])
        out.append(f'<circle cx="{cx:.2f}" cy="{cy:.2f}" r="4" fill="none" stroke="#222"/>')
        if record["kind"] == "city":
            out.append(f'<line x1="{x:.2f}" y1="{y:.2f}" x2="{cx:.2f}" y2="{cy:.2f}" stroke="#222"/>')
            out.append(f'<circle cx="{x:.2f}" cy="{y:.2f}" r="2.5" fill="#c92c27"/>')
        else:
            x, y = cx, cy
        # No collision displacement or viewport clamping in this diagnostic.
        out.append(f'<text x="{x+5:.2f}" y="{y-5:.2f}" font-family="sans-serif" font-size="12" fill="#7f100e" stroke="#fff" stroke-width="2" paint-order="stroke">{html.escape(record["name"])}</text>')
    for lon in range(7, 13):
        x, y = xy(*direct_project(grid, lon, 44.1))
        out.append(f'<text x="{x:.2f}" y="{height-17}" font-size="12">{lon}° E</text>')
    out.extend(['<path d="M 1300 100 L 1300 60 M 1300 100 L 1340 100" fill="none" stroke="#111" stroke-width="3"/>',
                '<text x="1293" y="53" font-size="18">N</text><text x="1347" y="106" font-size="18">E</text>', '</svg>'])
    return "\n".join(out).encode("utf-8")


def join_runtime(report, directory):
    """Join diagnostic records by stable identity; never use label order/name."""
    source = {p["id"]: p for p in report["records"]}
    output, checks, baseline = [], [], {}
    for path in sorted(directory.glob("[0-9][0-9]-*.json")):
        frame = json.loads(path.read_text(encoding="utf-8"))
        records = frame["labels"]["records"]
        ui_errors, rect_errors = [], []
        for runtime in records:
            record = source[runtime["id"]]
            expected = record["export_anchor_global_id"]
            if runtime["loaded_anchor_global_id"] != expected:
                raise ValueError("Rust loaded anchor identity differs from source audit")
            if runtime["loaded_coordinate"] != [record["local_q"], record["local_r"]]:
                raise ValueError("Rust coordinate differs from independent local-coordinate conversion")
            invariant = {key: runtime[key] for key in ("loaded_anchor_global_id", "loaded_coordinate", "world_anchor", "entity")}
            previous = baseline.setdefault(runtime["id"], invariant)
            if invariant != previous:
                raise ValueError("Anchor or label entity identity changed during view/layout diagnostics")
            if runtime["entity_text"] != runtime["name"]:
                raise ValueError("Label entity retained another place's text")
            if runtime["kind"] == "city":
                loaded = runtime["loaded_source_record"]
                if (loaded["geoname_id"] != record["source"]["geoname_id"]
                        or loaded["longitude"] != record["source_lon"] or loaded["latitude"] != record["source_lat"]):
                    raise ValueError("Rust-loaded source point differs from the frozen stable ID")
            if runtime.get("screen_anchor") and runtime.get("ui_anchor"):
                scale = frame["labels"]["ui_scale"]
                ui_errors.append(math.dist(runtime["screen_anchor"], [v * scale for v in runtime["ui_anchor"]]))
            if runtime.get("label_rect_ui") and runtime.get("computed_rect_ui"):
                rect_errors.append(max(abs(a - b) for a, b in zip(runtime["label_rect_ui"], runtime["computed_rect_ui"])))
            output.append(dict(view=path.stem, id=runtime["id"], source_record=record, runtime=runtime))
        for pick in frame["picking"]:
            if pick["coord"] != pick["picked"]:
                raise ValueError("Actual picking differs from displayed geographic cell")
        north, east = frame["north_screen_delta"], frame["east_screen_delta"]
        determinant = east[0] * north[1] - east[1] * north[0]
        checks.append(dict(view=path.stem, label_count=len(records),
            north_screen_delta=north, east_screen_delta=east,
            east_north_screen_determinant=determinant,
            orientation="proper" if determinant < 0 else "reflected" if determinant > 0 else "degenerate",
            maximum_ui_anchor_registration_error_px=max(ui_errors, default=0),
            maximum_final_rect_rounding_error_ui_px=max(rect_errors, default=0),
            picking=frame["picking"]))
    if not output:
        raise ValueError("No runtime probe frames found")
    return dict(identity_join="stable source ID", anchor_and_entity_invariants=True, checks=checks, records=output)


def compare_before(report, previous):
    before = {p["id"]: p for p in previous["records"]}
    if set(before) != {p["id"] for p in report["records"]}:
        raise ValueError("Named-place identity set changed")
    changed = []
    for record in report["records"]:
        old = before[record["id"]]
        if record["exported_record"] != old["exported_record"]:
            fields = sorted(key for key in set(record["exported_record"]) | set(old["exported_record"])
                            if record["exported_record"].get(key) != old["exported_record"].get(key))
            changed.append(dict(id=record["id"], changed_fields=fields))
            if record["kind"] != "lake" or fields != ["anchor_lonlat", "anchor_policy"]:
                raise ValueError("Place repair changed fields outside the lake label anchor")
    if report["source_sha256"] != previous["source_sha256"]:
        raise ValueError("Raw frozen geographic sources changed")
    unchanged = [name for name, value in previous["asset_sha256"].items()
                 if report["asset_sha256"].get(name) == value]
    changed_files = [name for name, value in previous["asset_sha256"].items()
                     if name in report["asset_sha256"] and report["asset_sha256"][name] != value]
    prior_only = sorted(previous["asset_sha256"].keys() - report["asset_sha256"].keys())
    protected = {"northern_italy.echmap", "candidate-data.json", "candidate-rivers.json", "diagnostic-geographic-rivers.geojson",
                 "macro_membership.json", "northern_italy_macrohexes.geojson", "northern_italy_metadata.json",
                 "northern_italy_microhexes.csv", "northern_italy_microhexes.geojson", "terrain-audit.json",
                 "terrain_catalogue.json", "terrain_rules_used.json", "urban-observations.json"}
    if not protected.issubset(unchanged):
        raise ValueError(f"Unrelated geographic layer changed: {protected - set(unchanged)}")
    return dict(changed_records=changed, unchanged_asset_files=unchanged, changed_asset_files=changed_files,
                prior_directory_only_files=prior_only, raw_source_hashes_unchanged=True,
                city_records_unchanged=True, lake_cell_ids_membership_and_fractions_unchanged=True,
                protected_geographic_layers_unchanged=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--asset-directory", default="map-generation/output/northern-italy-v3")
    parser.add_argument("--output", default="map-generation/reports/v3-geographic-labels")
    parser.add_argument("--runtime-directory", help="Actual app probe directory containing the six view JSON files")
    parser.add_argument("--compare-before", help="Previous source-audit.json retained before the repair")
    args = parser.parse_args()
    directory = inside(ROOT / args.asset_directory)
    destination = inside(ROOT / args.output, ROOT / "map-generation/reports")
    config = load_config(ROOT / "map-generation/northern-italy/v3.json")
    budget = Budget(config)
    budget.check(tree_bytes(destination))
    report, cells, lakes = audit(directory, config, budget)
    previous = None
    if args.compare_before:
        previous = json.loads(inside(ROOT / args.compare_before).read_text(encoding="utf-8"))
        report["comparison"] = compare_before(report, previous)
    content = json.dumps(report, indent=2, ensure_ascii=False, allow_nan=False).encode("utf-8")
    fields = ["id", "kind", "name", "source_lon", "source_lat", "projected_x_m", "projected_y_m",
              "containing_global_id", "geographic_containment", "export_anchor_global_id", "row", "col", "local_q", "local_r",
              "anchor_x_m", "anchor_y_m", "projection_error_m", "deliberate_hex_center_displacement_m", "data_visibility_reason"]
    stream = io.StringIO(newline="")
    writer = csv.DictWriter(stream, fieldnames=fields, extrasaction="ignore")
    writer.writeheader()
    writer.writerows(report["records"])
    payloads = {"source-audit.json": content, "source-audit.csv": stream.getvalue().encode("utf-8"),
                "raw-source-preview.svg": preview(report, cells, lakes)}
    if previous:
        comparison = dict(report["comparison"], before_sha256=previous["asset_sha256"],
                          after_sha256=report["asset_sha256"], raw_sources=report["source_sha256"])
        payloads["layer-hash-comparison.json"] = json.dumps(comparison, indent=2, ensure_ascii=False).encode("utf-8")
    if args.runtime_directory:
        joined = join_runtime(report, inside(ROOT / args.runtime_directory))
        payloads["runtime-source-audit.json"] = json.dumps(joined, indent=2, ensure_ascii=False, allow_nan=False).encode("utf-8")
        columns = ["view", "id", "name", "source_lon", "source_lat", "projected_x_m", "projected_y_m", "containing_global_id",
                   "geographic_containment", "export_anchor_global_id", "local_q", "local_r", "projection_error_m",
                   "source_world", "world_anchor", "screen_anchor", "ui_anchor", "label_rect_ui", "computed_rect_ui", "label_offset_ui", "visibility_reason"]
        stream = io.StringIO(newline="")
        writer = csv.DictWriter(stream, fieldnames=columns, extrasaction="ignore")
        writer.writeheader()
        for record in joined["records"]:
            merged = dict(record["source_record"], **record["runtime"], view=record["view"])
            writer.writerow({key: json.dumps(value) if isinstance(value, (list, dict)) else value for key, value in merged.items()})
        payloads["runtime-source-audit.csv"] = stream.getvalue().encode("utf-8")
    budget.check(tree_bytes(destination) + sum(map(len, payloads.values())))
    for name, payload in payloads.items():
        budget.write(destination / name, payload)
    print(json.dumps(dict(output=str(destination.relative_to(ROOT)),
        source_records=len(report["records"]), reassigned_settlements=report["frozen_settlements_reassigned"],
        maximum_city_projection_error_m=max(p["projection_error_m"] for p in report["records"] if p["kind"] == "city"),
        legacy_cell_centres_outside_water=[p["id"] for p in report["records"] if p["kind"] == "lake" and not p["anchor_center_inside_named_lake"]],
        current_geographic_anchors_outside_water=[p["id"] for p in report["records"] if p["kind"] == "lake" and not p["geographic_anchor_inside_named_lake"]]), indent=2))


if __name__ == "__main__":
    main()
