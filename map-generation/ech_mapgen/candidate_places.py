"""Offline named city associations and lake portions on the loaded V2 grid.

City membership is a bounded, connected inference from classified urban cells,
not a municipality boundary. Point labels survive when their own cell is rural.
Lake names require explicit reviewed ID/point overrides; GSHHG has no names.
No population is allocated, duplicated or changed by this module.
"""

from __future__ import annotations

import collections
import hashlib
import heapq
import html
import json
import math
import time

import fiona
from pyproj import CRS, Transformer
import shapely
from shapely.geometry import Point, shape

from .candidate_grid import grid_crs, polygons_in, projected_polygon, read_grid
from .candidate_terrain import DIRECTIONS, source_path

VERSION = "0.2.0"


def _require(condition, message):
    if not condition:
        raise ValueError(message)


def _neighbors(cells):
    axial = {(c["col"] - c["row"] // 2, c["row"]): c["global_id"] for c in cells}
    _require(len(axial) == len(cells), "Duplicate cell coordinate")
    return {gid: sorted(axial[(q + dq, r + dr)] for dq, dr in DIRECTIONS
                        if (q + dq, r + dr) in axial)
            for (q, r), gid in sorted(axial.items())}


def associate_cities(cells, settlements, centers, policy):
    """Compete along urban neighbours; the winning cells stay seed-connected.

    All graph sides have the same grid length. Priority is minimum side count,
    then descending GeoNames population rank, then stable GeoNames ID. A losing
    frontier never propagates through another city's cells. A radial bound is
    measured in the unchanged grid's projected metres, not ground metres.
    """
    minimum = policy["city_minimum_source_population"]
    radius = policy["city_maximum_projected_distance_m"]
    _require(type(minimum) is int and minimum >= 0, "Invalid city population rank minimum")
    _require(isinstance(radius, (int, float)) and math.isfinite(radius) and radius > 0,
             "Invalid city association distance")
    by_id = {c["global_id"]: c for c in cells}
    _require(len(by_id) == len(cells), "Duplicate cell ID")
    _require(set(centers) == set(by_id), "Cell centre identities differ")
    urban = {gid for gid, cell in by_id.items()
             if cell["urban_id"] > 0 and cell["special_surface_id"] == 0}
    places = sorted((p for p in settlements
                     if p["source_population_for_label_rank"] >= minimum
                     and p["feature_code"] != "PPLX"), key=lambda p: p["geoname_id"])
    _require(len({p["geoname_id"] for p in places}) == len(places), "Duplicate GeoNames ID")
    neighbors = _neighbors(cells)
    queue, seeds, records = [], {}, {}
    for place in places:
        pid, gid = place["geoname_id"], place["global_id"]
        _require(gid in by_id, "City anchor outside loaded cells")
        _require(type(pid) is int and pid > 0 and isinstance(place["name"], str)
                 and bool(place["name"].strip()), "Invalid city identity")
        seeds[pid] = gid
        records[pid] = dict(id=f"geonames:{pid}", name=place["name"],
            anchor_global_id=gid, member_global_ids=[], geoname_id=pid,
            source_population_for_label_rank=place["source_population_for_label_rank"],
            source_reference=f"https://www.geonames.org/{pid}/")
        if gid in urban:
            heapq.heappush(queue, (0, -place["source_population_for_label_rank"], pid, gid))
    owners = {}
    while queue:
        distance, population_rank, pid, gid = heapq.heappop(queue)
        if gid in owners:
            continue
        owners[gid] = pid
        for neighbor in neighbors[gid]:
            if neighbor in owners or neighbor not in urban:
                continue
            sx, sy = centers[seeds[pid]]
            nx, ny = centers[neighbor]
            if math.hypot(nx - sx, ny - sy) <= radius:
                heapq.heappush(queue, (distance + 1, population_rank, pid, neighbor))
    for gid, pid in sorted(owners.items()):
        records[pid]["member_global_ids"].append(gid)
    result = sorted(records.values(), key=lambda p: p["id"])
    return result, dict(major_city_labels=len(result), associated_urban_cells=len(owners),
        point_only_cities=[p["id"] for p in result if not p["member_global_ids"]],
        unassociated_urban_cells=sorted(urban - owners.keys()),
        city_membership="connected classified urban cells; inferred association, not administrative boundaries",
        city_competition="fewest neighbour steps, higher source population rank, lower GeoNames ID",
        city_distance_units="loaded grid projected metres from anchor cell centre")


def lake_portions(polygons, lakes, minimum_fraction):
    """Assign actual lake area; islands must already be removed from geometries.

    A shoreline cell may contain a named lake while retaining its land terrain.
    If several lakes overlap a cell, the greatest actual water area wins, then
    the stable source ID. Smaller overlapping portions remain in diagnostics.
    """
    _require(isinstance(minimum_fraction, (int, float)) and math.isfinite(minimum_fraction)
             and 0 < minimum_fraction <= 1, "Invalid minimum lake portion")
    ids = sorted(polygons)
    _require(all(polygons[gid].is_valid and polygons[gid].area > 0 for gid in ids),
             "Invalid lake allocation cell geometry")
    lake_ids = [lake["id"] for lake in lakes]
    _require(len(lake_ids) == len(set(lake_ids)), "Duplicate lake ID")
    tree = shapely.STRtree([polygons[gid] for gid in ids])
    candidates = collections.defaultdict(list)
    for lake in sorted(lakes, key=lambda p: p["id"]):
        geometry = lake["geometry"]
        _require(geometry.is_valid, "Invalid lake geometry")
        for index in sorted(tree.query(geometry, predicate="intersects").tolist()):
            gid = ids[index]
            fraction = geometry.intersection(polygons[gid]).area / polygons[gid].area
            if fraction >= minimum_fraction:
                candidates[gid].append((min(1.0, fraction), lake["id"]))
    owned = collections.defaultdict(list)
    conflicts = []
    for gid, alternatives in sorted(candidates.items()):
        alternatives.sort(key=lambda item: (-item[0], item[1]))
        fraction, lake_id = alternatives[0]
        owned[lake_id].append(dict(global_id=gid, fraction=fraction))
        if len(alternatives) > 1:
            conflicts.append(dict(global_id=gid, selected_lake_id=lake_id,
                omitted_lake_ids=[candidate[1] for candidate in alternatives[1:]]))
    result, omitted = [], []
    for lake in sorted(lakes, key=lambda p: p["id"]):
        fractions = owned[lake["id"]]
        if not fractions:
            omitted.append(lake["id"])
            continue
        anchor = min(fractions, key=lambda p: (-p["fraction"], p["global_id"]))["global_id"]
        # The best-covered cell can have its centre on land for a narrow or
        # curved lake. Keep the established cell/member identities and choose
        # a real interior point of its clipped water portion for text anchoring.
        interior = lake["geometry"].intersection(polygons[anchor]).representative_point()
        _require(lake["geometry"].contains(interior) and polygons[anchor].contains(interior),
                 "Lake label anchor is not inside its named water portion")
        result.append(dict(id=lake["id"], name=lake["name"], anchor_global_id=anchor,
            anchor_area_xy=[interior.x, interior.y],
            member_global_ids=[p["global_id"] for p in fractions],
            member_cell_fractions=fractions, source_reference=lake["source_reference"]))
    return result, dict(lake_overlap_conflicts=conflicts,
        named_lakes_below_cell_portion_threshold=omitted,
        lake_cell_portion_threshold=minimum_fraction,
        lake_membership="actual named lake polygon area minus lake-island hierarchy; shoreline portions are not whole water cells")


def read_named_lakes(raw_root, manifest, geographic_domain, policy, check=lambda: None):
    """Read only regional archive-backed GSHHG levels; do not extract the ZIP."""
    archive = source_path(raw_root, manifest, "gshhg-2.3.7")
    levels, counts = {}, {}
    with fiona.Env(GDAL_PAM_ENABLED="NO", PROJ_NETWORK="OFF"):
        for level in (2, 3, 4):
            check()
            found = {}
            member = f"GSHHS_shp/f/GSHHS_f_L{level}.shp"
            with fiona.open(f"zip://{archive.as_posix()}!{member}") as source:
                _require(CRS(source.crs) == CRS("EPSG:4326"), "GSHHG CRS mismatch")
                _require("id" in source.schema["properties"] and "parent_id" in source.schema["properties"],
                         "GSHHG ID hierarchy unavailable")
                for feature in source.filter(bbox=geographic_domain.bounds):
                    geometry = shape(feature["geometry"])
                    _require(geometry.is_valid, "Invalid GSHHG lake geometry")
                    if geometry.intersects(geographic_domain):
                        identity = str(feature["properties"]["id"])
                        _require(identity not in found, "Duplicate GSHHG polygon ID")
                        found[identity] = dict(geometry=geometry,
                            parent_id=str(feature["properties"]["parent_id"]))
            levels[level] = found
            counts[str(level)] = len(found)
    islands = shapely.union_all([p["geometry"] for p in levels[3].values()])
    overrides = policy["lake_name_overrides"]
    _require(len({str(p["gshhg_id"]) for p in overrides}) == len(overrides), "Duplicate lake name override")
    named, used = [], set()
    for override in sorted(overrides, key=lambda p: str(p["gshhg_id"])):
        identity = str(override["gshhg_id"])
        _require(identity in levels[2], "Named lake override outside loaded domain")
        geometry = levels[2][identity]["geometry"]
        seed = override["evidence_point_lonlat"]
        _require(len(seed) == 2 and all(math.isfinite(v) for v in seed), "Invalid lake evidence point")
        _require(geometry.contains(Point(*seed)), "Lake evidence point does not match GSHHG identity")
        _require(isinstance(override["name"], str) and bool(override["name"].strip())
                 and isinstance(override["source_reference"], str)
                 and override["source_reference"].startswith("https://"), "Missing lake name evidence")
        # L4 ponds are separate lakes, not additional portions of their enclosing L2.
        water = geometry.difference(islands).intersection(geographic_domain)
        _require(geometry.difference(islands).contains(Point(*seed)),
                 "Lake evidence point falls on a lake island")
        named.append(dict(id=f"gshhg:2.3.7:L2:{identity}", name=override["name"], geometry=water,
            source_reference=override["source_reference"]))
        used.add(identity)
    return named, dict(gshhg_regional_polygons=counts, archive_extracted=False,
        unnamed_gshhg_lake_ids=sorted(set(levels[2]) - used),
        unnamed_gshhg_pond_ids=sorted(levels[4]),
        lake_name_provenance="explicit geographic name overrides; GSHHG contains geometry and IDs, not names",
        lake_name_overrides=overrides)


def build_lakes(cells, grid, raw_root, manifest, config):
    """Measure source lake portions once; its cache identity excludes urban rules."""
    started = time.perf_counter()
    policy = config["places"]
    check = config.get("_check_budget", lambda: None)
    check()
    geographic = polygons_in(cells, grid, "EPSG:4326", config["geometry_segment_max_m"])
    domain = shapely.union_all(geographic)
    lakes, source_report = read_named_lakes(raw_root, manifest, domain, policy, check)
    area_crs = config["terrain_area_crs"]
    transform = Transformer.from_crs("EPSG:4326", area_crs, always_xy=True)
    for lake in lakes:
        lake["geometry"] = shapely.transform(shapely.segmentize(lake["geometry"],
            config["shoreline_segment_max_degrees"]), transform.transform, interleaved=False)
    polygons = dict(zip((c["global_id"] for c in cells),
                       polygons_in(cells, grid, area_crs, config["geometry_segment_max_m"])))
    named_lakes, lake_report = lake_portions(polygons, lakes, policy["lake_minimum_cell_fraction"])
    geographic_anchor = Transformer.from_crs(area_crs, "EPSG:4326", always_xy=True)
    for lake in named_lakes:
        lake["anchor_lonlat"] = list(geographic_anchor.transform(*lake.pop("anchor_area_xy")))
        lake["anchor_policy"] = "lake_interior_point"
    check()
    return named_lakes, dict(version=VERSION, lake_seconds=time.perf_counter()-started,
        named_lakes=len(named_lakes), named_lake_cells=sum(len(p["member_global_ids"]) for p in named_lakes),
        area_crs=area_crs, **source_report, **lake_report)


def build_places(cells, grid, population, raw_root, manifest, config):
    started = time.perf_counter()
    check = config.get("_check_budget", lambda: None)
    check()
    centers = {c["global_id"]: tuple(projected_polygon(c, grid).centroid.coords)[0] for c in cells}
    cities, city_report = associate_cities(cells, population["settlements"], centers, config["places"])
    cached = config.get("_cached_lake_result")
    named_lakes, lake_report = cached if cached is not None else build_lakes(cells, grid, raw_root, manifest, config)
    result = dict(schema_version=1, cities=cities, lakes=named_lakes)
    check()
    return result, dict(**lake_report, seconds=time.perf_counter()-started,
        lake_cache_reused=cached is not None, **city_report)


def preview_places(directory, budget):
    """Write a bounded, north-up SVG; runtime labels use the same sidecar."""
    budget.check()
    grid, cells, _ = read_grid(directory)
    data = json.loads((directory / "candidate-places.json").read_text(encoding="utf-8"))
    polygons = {c["global_id"]: projected_polygon(c, grid) for c in cells}
    bounds = shapely.union_all(list(polygons.values())).bounds
    scale = min(1000 / (bounds[2] - bounds[0]), 975 / (bounds[3] - bounds[1]))
    def xy(x, y):
        return 50 + (x - bounds[0]) * scale, 75 + (bounds[3] - y) * scale
    def polygon_text(geometry):
        return " ".join(f"{x:.2f},{y:.2f}" for x, y in (xy(*p) for p in geometry.exterior.coords))
    owners = {gid: place for place in data["cities"] for gid in place["member_global_ids"]}
    lake_members = {gid for place in data["lakes"] for gid in place["member_global_ids"]}
    colors = {place["id"]: f'hsl({int(hashlib.sha256(place["id"].encode()).hexdigest()[:8], 16) % 360},42%,78%)'
              for place in data["cities"]}
    parts = ['<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="1250" viewBox="0 0 1100 1250">',
        '<rect width="1100" height="1250" fill="#f7f5ec"/>',
        '<text x="25" y="29" font-family="sans-serif" font-size="22">Project Echelon — Northern Italy V3 named places</text>',
        '<text x="25" y="51" font-family="sans-serif" font-size="12">Loaded V2 grid · north up · modern source names · urban associations inferred from connected built cells</text>']
    for cell in sorted(cells, key=lambda c: c["global_id"]):
        gid = cell["global_id"]
        fill = colors[owners[gid]["id"]] if gid in owners else "#dce8ed" if cell["special_surface_id"] == 1 else "#e8e5d8"
        stroke = "#367592" if gid in lake_members else "#aca99e"
        width = 1.15 if gid in lake_members else .3
        parts.append(f'<polygon points="{polygon_text(polygons[gid])}" fill="{fill}" stroke="{stroke}" stroke-width="{width}"/>')
    occupied, omitted = [], []
    labels = [("city", p) for p in sorted(data["cities"],
               key=lambda p: (-p["source_population_for_label_rank"], p["id"]))]
    labels += [("lake", p) for p in sorted(data["lakes"], key=lambda p: (-len(p["member_global_ids"]), p["id"]))]
    geographic_anchor = Transformer.from_crs("EPSG:4326", grid_crs(grid), always_xy=True)
    for kind, place in labels:
        anchor = polygons[place["anchor_global_id"]].centroid
        if "anchor_lonlat" in place:
            anchor = Point(*geographic_anchor.transform(*place["anchor_lonlat"]))
        px, py = xy(anchor.x, anchor.y)
        fontsize = 13 if kind == "lake" else 12
        width = len(place["name"]) * fontsize * .64 + 6
        chosen = None
        for dx, dy in ((7, -7), (7, 16), (-width - 7, -7), (-width - 7, 16),
                       (7, -25), (7, 34), (-width - 7, -25), (-width - 7, 34),
                       (7, -43), (7, 52), (-width - 7, -43), (-width - 7, 52)):
            left, bottom = px + dx, py + dy
            rect = (left - 2, bottom - fontsize - 2, left + width, bottom + 4)
            if rect[0] < 25 or rect[2] > 1075 or rect[1] < 62 or rect[3] > 1060:
                continue
            if any(rect[0] < r[2] and rect[2] > r[0] and rect[1] < r[3] and rect[3] > r[1] for r in occupied):
                continue
            chosen = left, bottom, rect
            break
        color = "#165270" if kind == "lake" else "#25221c"
        parts.append(f'<circle cx="{px:.2f}" cy="{py:.2f}" r="2.4" fill="{color}"/>')
        if chosen is None:
            omitted.append(place["name"])
            continue
        left, bottom, rect = chosen
        occupied.append(rect)
        line_x = left if left > px else left + width
        parts.append(f'<path d="M {px:.2f} {py:.2f} L {line_x:.2f} {bottom - 4:.2f}" stroke="{color}" stroke-width=".6" fill="none"/>')
        style = "italic" if kind == "lake" else "normal"
        parts.append(f'<text x="{left:.2f}" y="{bottom:.2f}" font-family="sans-serif" font-style="{style}" font-weight="600" font-size="{fontsize}" fill="{color}" stroke="#f7f5ec" stroke-width="3" paint-order="stroke">{html.escape(place["name"])}</text>')
    captions = [
        "Pastel cells: exclusive inferred urban areas, bounded by the configured grid distance; never municipal boundaries.",
        "City dots/names: major GeoNames places selected by source population rank, including rural anchor cells.",
        "Blue cell outlines: named lake portions above the configured area threshold; shore terrain and lake islands are retained.",
        "Lake names: explicit geographic overrides with official name references; GSHHG supplies unnamed source polygons.",
        "Town and city categories remain independent of city names. This layer does not add or redistribute population.",
        f'{len(data["cities"])} city labels; {len(data["lakes"])} named lakes; all membership IDs and fractions: candidate-places.json.',
    ]
    if omitted:
        captions.append("Labels omitted only for preview overlap: " + ", ".join(omitted))
    for index, caption in enumerate(captions):
        parts.append(f'<text x="25" y="{1090 + index * 21}" font-family="sans-serif" font-size="12">{html.escape(caption)}</text>')
    parts.append("</svg>")
    filename = "preview-places.svg"
    budget.write(directory / filename, "\n".join(parts).encode("utf-8"))
    return filename
