"""Candidate-only raster/shoreline adapters; no global raster materialisation.

The V2 grid is input, never generated here. Pixel intersections are measured in
ETRS89/LAEA Europe (EPSG:3035); GHSL's source Mollweide is already equal area.
Cell edges are densified to <=250 projected metres before transformation.
Raster pixel edges use their supplied corners (at most ~460 m here).

Conversion v1: ESA classes map to the existing eight channels. Mosaic weights
are declared assumptions, not measured component fractions. GSHHG full-resolution
levels 1..4 control water; ESA disagreements remain in the audit. Remaining
nonwater channels keep their observed proportions. A wholly raster-water cell
made land by GSHHG has an explicitly flagged grass/shrub proxy. GHSL built area
supports, but never adds to, ESA urban land: max(ESA built, GHSL area fraction).
V2 retains its classification. V3 carries an explicit configurable urban policy;
the nonurban terrain rules and measured source fractions remain unchanged.
"""

from __future__ import annotations

import collections
import contextlib
import json
import math
import os
from pathlib import Path
import time
import warnings
import zipfile

os.environ["GDAL_PAM_ENABLED"] = "NO"
os.environ["PROJ_NETWORK"] = "OFF"
os.environ["CPL_VSIL_CURL_ALLOWED_EXTENSIONS"] = ""

import fiona
import numpy as np
import pyproj
import rasterio
from rasterio.windows import Window, from_bounds
import shapely
from shapely.geometry import Polygon, box, shape
from shapely.ops import transform, unary_union

from .candidate_grid import grid_crs, projected_polygon

pyproj.network.set_network_enabled(False)

VERSION = "0.1.0"
CHANNELS = ("built", "cropland", "forest", "grass_shrub", "wetland", "water", "bare", "snow")
ELEVATION_VARIABLES = {
    "mean": "surface_altitude",
    "minimum": "surface_altitude_minimum",
    "maximum": "surface_altitude_maximum",
}
DIRECTIONS = ((1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1))

# All mixtures are candidate conversion assumptions. The labels are categories,
# so their percentages must not be presented as remotely observed proportions.
CLASS_WEIGHTS = {
    10: {"cropland": 1}, 11: {"cropland": 1}, 12: {"cropland": 1},
    20: {"cropland": 1},
    30: {"cropland": .6, "forest": .2, "grass_shrub": .2},
    40: {"cropland": .4, "forest": .3, "grass_shrub": .3},
    **{v: {"forest": 1} for v in (50, 60, 61, 62, 70, 71, 72, 80, 81, 82, 90)},
    100: {"forest": .6, "grass_shrub": .4},
    110: {"forest": .4, "grass_shrub": .6},
    **{v: {"grass_shrub": 1} for v in (120, 121, 122, 130, 140)},
    150: {"bare": .85, "grass_shrub": .15},
    151: {"bare": .85, "forest": .15},
    152: {"bare": .85, "grass_shrub": .15},
    153: {"bare": .85, "grass_shrub": .15},
    **{v: {"wetland": 1} for v in (160, 170, 180)},
    190: {"built": 1}, **{v: {"bare": 1} for v in (200, 201, 202)},
    210: {"water": 1}, 220: {"snow": 1},
}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def source_path(raw_root, manifest, key):
    """Resolve an existing manifest member without allowing path escapes."""
    root = Path(raw_root).resolve(strict=True)
    entry = manifest["assets"][key]
    path = (root / entry["asset"]["relative_path"]).resolve(strict=True)
    require(path.is_relative_to(root) and path.is_file(), "source escapes raw store")
    return path


def cell_geographic_polygon(cell, grid, segment_max_m=250.0):
    """Use loaded V2 exact lattice vertices and the stored spherical Mercator."""
    inverse = pyproj.Transformer.from_crs(grid_crs(grid), "EPSG:4326", always_xy=True)
    require(segment_max_m > 0, "geometry segment length must be positive")
    return transform(inverse.transform, shapely.segmentize(projected_polygon(cell, grid), segment_max_m))


def _window(dataset, bounds):
    raw = from_bounds(*bounds, transform=dataset.transform)
    c0, r0 = max(0, math.floor(raw.col_off)), max(0, math.floor(raw.row_off))
    c1 = min(dataset.width, math.ceil(raw.col_off + raw.width))
    r1 = min(dataset.height, math.ceil(raw.row_off + raw.height))
    if c1 <= c0 or r1 <= r0:
        return None
    return Window(c0, r0, c1-c0, r1-r0)


def valid_values(values, nodata):
    """Zero and negative elevations are valid; only the mask/NoData excludes."""
    valid = np.isfinite(values)
    if nodata is not None:
        valid &= values != nodata
    return valid


def overlap_samples(dataset, geographic_polygon, area_crs="EPSG:3035"):
    """Return data/validity/overlap areas for one small intersecting window.

    No source mask is turned into water or zero. Caller retains missing area.
    A vectorised GEOS intersection replaces centre sampling and all-touched
    approximations. The supplied affine transform is used verbatim.
    """
    to_source = pyproj.Transformer.from_crs("EPSG:4326", dataset.crs, always_xy=True)
    source_polygon = transform(to_source.transform, geographic_polygon)
    window = _window(dataset, source_polygon.bounds)
    if window is None:
        return np.array([]), np.array([], dtype=bool), np.array([]), None
    values = dataset.read(1, window=window)
    mask = dataset.read_masks(1, window=window) > 0
    rows, cols = np.indices(values.shape, dtype=float)
    rows += window.row_off
    cols += window.col_off
    t = dataset.transform
    require(t.b == 0 and t.d == 0 and t.a > 0 and t.e < 0, "unsupported raster orientation")
    x0, x1 = t.c + cols*t.a, t.c + (cols+1)*t.a
    y0, y1 = t.f + rows*t.e, t.f + (rows+1)*t.e
    corners = np.stack([
        np.stack([x0, y0], -1), np.stack([x1, y0], -1),
        np.stack([x1, y1], -1), np.stack([x0, y1], -1),
        np.stack([x0, y0], -1)], -2).reshape(-1, 5, 2)
    if pyproj.CRS.from_user_input(dataset.crs) != pyproj.CRS.from_user_input(area_crs):
        to_area = pyproj.Transformer.from_crs(dataset.crs, area_crs, always_xy=True)
        corners[..., 0], corners[..., 1] = to_area.transform(corners[..., 0], corners[..., 1])
        area_polygon = transform(to_area.transform, source_polygon)
    else:
        area_polygon = source_polygon
    pixels = shapely.polygons(corners)
    areas = shapely.area(shapely.intersection(pixels, area_polygon))
    values = values.ravel()
    valid = mask.ravel() & valid_values(values, dataset.nodata)
    values = values.astype(float) * dataset.scales[0] + dataset.offsets[0]
    selected = areas > 1e-8
    return values[selected], valid[selected], areas[selected], window


def class_fractions(values, valid, areas, total_area):
    """Unknown/missing area remains explicit and never renormalises away."""
    fractions = {channel: 0.0 for channel in CHANNELS}
    source = {}
    unknown = 0.0
    for value in sorted(set(values[valid].astype(int))):
        amount = float(areas[valid & (values == value)].sum()) / total_area
        source[str(value)] = amount
        weights = CLASS_WEIGHTS.get(value)
        if weights is None:
            unknown += amount
        else:
            for channel, weight in weights.items():
                fractions[channel] += amount * weight
    coverage = float(areas[valid].sum()) / total_area
    return fractions, source, coverage, unknown


def inspect_elevation(dataset, statistic):
    name = ELEVATION_VARIABLES[statistic]
    tags = dataset.tags(1)
    require(tags.get("NETCDF_VARNAME") == name and tags.get("standard_name") == name,
            "wrong GMTED variable or semantic metadata")
    require(dataset.crs == rasterio.crs.CRS.from_epsg(4326), "GMTED CRS mismatch")
    require((dataset.width, dataset.height) == (86400, 33600), "GMTED dimensions mismatch")
    require(dataset.units == ("m",) and dataset.scales == (1.0,) and dataset.offsets == (0.0,),
            "GMTED units/scale/offset mismatch")
    require(dataset.nodata == -32768 and dataset.transform.a > 0 and dataset.transform.e < 0,
            "GMTED NoData/orientation mismatch")
    require(abs(dataset.transform.a - 1/240) < 1e-12 and abs(dataset.transform.e + 1/240) < 1e-12,
            "GMTED resolution mismatch")
    require(abs(dataset.transform.c + 180.00013888888893) < 1e-10 and
            abs(dataset.transform.f - 83.999861111111) < 1e-10,
            "GMTED supplied small origin offset changed")
    require("EGM96" in dataset.tags().get("NC_GLOBAL#comment", ""), "GMTED vertical reference missing")
    return {"variable": name, "crs": dataset.crs.to_string(), "shape": [dataset.height, dataset.width],
            "transform": list(dataset.transform)[:6], "bounds": list(dataset.bounds),
            "units": "m", "nodata": -32768, "scale": 1, "offset": 0, "vertical_reference": "EGM96",
            "first_pixel_centre": list(dataset.xy(0, 0)),
            "pixel_convention": "supplied outer affine bounds; centres at col+0.5,row+0.5"}


def auxiliary_coordinate_array(dataset):
    """Prove the two named CF bounds arrays; never assign them a spatial CRS."""
    name = dataset.tags(1).get("NETCDF_VARNAME")
    axis = {"lat_bnds": ("lat", "degrees_north", 33600),
            "lon_bnds": ("lon", "degrees_east", 86400)}.get(name)
    return bool(axis and dataset.width == 2 and dataset.height == axis[2]
                and dataset.units == (axis[1],) and dataset.tags().get(axis[0]+"#bounds") == name)


def hierarchy_water(domain, levels):
    """Land, lake, island-in-lake, pond-in-island-in-lake precedence."""
    land = levels.get(1, Polygon())
    water = domain.difference(land)
    water = water.union(levels.get(2, Polygon())).difference(levels.get(3, Polygon()))
    return water.union(levels.get(4, Polygon())).intersection(domain)


def load_water(raw_root, manifest, geographic_domain):
    start = time.perf_counter()
    archive = source_path(raw_root, manifest, "gshhg-2.3.7")
    levels, info = {}, []
    # One archive-backed spatial pass per hierarchy level, never per hex.
    with fiona.Env(GDAL_PAM_ENABLED="NO", PROJ_NETWORK="OFF"):
        for level in range(1, 5):
            member = f"GSHHS_shp/f/GSHHS_f_L{level}.shp"
            clipped = []
            with fiona.open(f"zip://{archive.as_posix()}!{member}") as collection:
                require(pyproj.CRS(collection.crs) == pyproj.CRS("EPSG:4326"), "GSHHG CRS mismatch")
                for feature in collection.filter(bbox=geographic_domain.bounds):
                    geom = shape(feature["geometry"])
                    require(geom.is_valid, f"invalid GSHHG geometry {feature['id']}")
                    cut = geom.intersection(geographic_domain)
                    if not cut.is_empty:
                        clipped.append(cut)
                levels[level] = unary_union(clipped)
                info.append({"level": level, "intersecting_features": len(clipped), "member": member})
    water = hierarchy_water(geographic_domain, levels)
    return water, {"resolution": "f", "levels": info, "archive_extracted": False,
                   "read_seconds": time.perf_counter()-start,
                   "precedence": "L1 land, L2 lake, L3 lake-island, L4 pond; overrides raster water"}


def combine_cover(cover, water_fraction, built_fraction):
    """Explicit candidate proxy conversion, separate from V2 thresholds."""
    require(abs(math.fsum(cover.values())-1) < 2e-6, "missing land cover cannot be exported as full coverage")
    result = dict(cover)
    nonwater = max(0.0, 1.0-water_fraction)
    observed_land = math.fsum(v for k, v in cover.items() if k != "water")
    land_proxy = nonwater > 1e-9 and observed_land <= 1e-12
    for channel in CHANNELS:
        if channel != "water":
            result[channel] = cover[channel]*nonwater/observed_land if observed_land > 1e-12 else 0.0
    if land_proxy:
        result["grass_shrub"] = nonwater
    result["water"] = water_fraction
    target_built = min(nonwater, max(result["built"], built_fraction))
    other_land = nonwater-result["built"]
    if other_land > 1e-12:
        factor = (nonwater-target_built)/other_land
        for channel in CHANNELS:
            if channel not in ("built", "water"):
                result[channel] *= factor
    result["built"] = target_built
    # Remove only floating point residuals, never source missingness.
    residual = 1.0-math.fsum(result.values())
    result[max(result, key=result.get)] += residual
    return result, land_proxy


def validate_urban_policy(policy):
    """Validate versioned units, denominator and configurable urban thresholds."""
    keys = {"policy_version", "metric", "denominator", "town_threshold", "city_threshold",
            "city_min_component", "missing_coverage"}
    require(isinstance(policy, dict) and set(policy) == keys, "Unsupported V3 urban policy fields")
    require(type(policy["policy_version"]) is int and policy["policy_version"] == 1
            and policy["metric"] == "combined-built-proxy-v1"
            and policy["denominator"] in ("whole_hex", "nonwater")
            and policy["missing_coverage"] == "reject", "Unsupported V3 urban policy units or coverage")
    require(all(type(policy[key]) in (int, float) and math.isfinite(policy[key])
                for key in ("town_threshold", "city_threshold"))
            and 0 <= policy["town_threshold"] < policy["city_threshold"] <= 1,
            "Invalid V3 urban thresholds")
    require(type(policy["city_min_component"]) is int and 1 <= policy["city_min_component"] <= 217,
            "Invalid V3 urban component bound")
    return policy


def validate_terrain_rules(rules):
    """Keep nonurban terrain fixed while permitting only a validated V3 urban policy."""
    require(isinstance(rules, dict) and type(rules.get("version")) is int
            and rules["version"] in (1, 2), "Unsupported terrain rules version")
    expected = dict(version=1, mountains=dict(mean_elevation_m=1200.0, relief_m=500.0),
        hills=dict(mean_elevation_m=450.0, relief_m=180.0),
        natural_cover=dict(forest_nonwater=.3, wetland_nonwater=.2, bare_nonwater=.5),
        urban=dict(town_nonwater=.1, city_nonwater=.35, city_min_component=2),
        special=dict(water_total=.6, snow_nonwater=.5))
    if rules["version"] == 2:
        expected.update(version=2, urban=validate_urban_policy(rules.get("urban")))
    require(json.dumps(rules, sort_keys=True, allow_nan=False) == json.dumps(expected, sort_keys=True),
            "Unsupported terrain rules outside the effective urban policy")
    return rules["version"] == 2


def classify(cells, rules):
    """Classify measured fractions with fixed V2 rules or the explicit V3 urban policy."""
    v3 = validate_terrain_rules(rules)
    policy = rules["urban"]
    by_axial = {(c["col"]-c["row"]//2, c["row"]): c for c in cells}
    by_id = {c["global_id"]: c for c in cells}
    dense = set()
    for c in cells:
        c.setdefault("terrain_audit", {})
        landform = next((n for n, group in ((2, "mountains"), (1, "hills"))
                         if c["relief_m"] >= rules[group]["relief_m"] or c["elev_mean_m"] >= rules[group]["mean_elevation_m"]), 0)
        water = c["water_fraction"]
        relative = {ch: c[ch+"_fraction"]/(1-water) if 1-water > 1e-12 else 0 for ch in CHANNELS if ch != "water"}
        if v3:
            audit = c["terrain_audit"]
            coverage = [audit.get("landcover_coverage"), audit.get("built_coverage")]
            unknown = audit.get("unknown_class_fraction")
            require(all(type(value) in (int, float) and math.isfinite(value)
                        and 1-2e-6 <= value <= 1+2e-6 for value in coverage)
                    and type(unknown) in (int, float) and math.isfinite(unknown) and 0 <= unknown <= 2e-6,
                    "V3 urban policy rejects missing or unknown source coverage")
        natural = next((n for n, ch in ((2, "wetland"), (1, "forest"), (3, "bare"))
                        if relative[ch] >= rules["natural_cover"][ch+"_nonwater"]), 0)
        special = 1 if water >= rules["special"]["water_total"] else 2 if relative["snow"] >= rules["special"]["snow_nonwater"] else 0
        urban_fraction = c["built_fraction"] if v3 and policy["denominator"] == "whole_hex" else relative["built"]
        town_threshold = policy["town_threshold"] if v3 else policy["town_nonwater"]
        city_threshold = policy["city_threshold"] if v3 else policy["city_nonwater"]
        urban = int(urban_fraction >= town_threshold and (not v3 or special == 0))
        c.update(landform_id=landform, natural_cover_id=natural, urban_id=urban,
                 special_surface_id=special, settlement_boundary_uncertain=False)
        if special == 0 and urban_fraction >= city_threshold:
            dense.add(c["global_id"])

    def neighbors(c):
        q, r = c["col"]-c["row"]//2, c["row"]
        return [by_axial.get((q+dq, r+dr)) for dq, dr in DIRECTIONS]

    remaining = set(dense)
    while remaining:
        seed = min(remaining)
        remaining.remove(seed)
        component, todo, cropped = [seed], collections.deque([seed]), False
        while todo:
            for neighbor in neighbors(by_id[todo.popleft()]):
                if neighbor is None:
                    cropped = True
                elif neighbor["global_id"] in remaining:
                    gid = neighbor["global_id"]
                    remaining.remove(gid)
                    component.append(gid)
                    todo.append(gid)
        for gid in component:
            c = by_id[gid]
            c["settlement_boundary_uncertain"] = cropped
            if len(component) >= rules["urban"]["city_min_component"]:
                c["urban_id"] = 2
    for c in cells:
        if c["urban_id"] and any(n is None for n in neighbors(c)):
            c["settlement_boundary_uncertain"] = True
        c["terrain_id"] = (17+c["special_surface_id"] if c["special_surface_id"] else
                           9+3*c["urban_id"]+c["landform_id"] if c["urban_id"] else
                           3*c["natural_cover_id"]+c["landform_id"])
        c["terrain_audit"]["classification_reason"] = {
            "rules": "echelon-hybrid-terrain-v2 rules version 2; Northern Italy V3" if v3 else "unchanged echelon-hybrid-terrain-v2 version 1",
            "landform": "relief OR mean elevation", "natural_cover": "nonwater channel thresholds",
            "urban": f"combined built proxy / {policy['denominator']}; town >= {policy['town_threshold']}; city >= {policy['city_threshold']}; special surfaces excluded; connected dense component" if v3 else "built nonwater fraction plus connected dense component",
            "landform_id": c["landform_id"], "natural_cover_id": c["natural_cover_id"],
            "urban_id": c["urban_id"], "special_surface_id": c["special_surface_id"]}


def _quantized(fractions):
    scaled = [255*fractions[ch] for ch in CHANNELS]
    values = [math.floor(v) for v in scaled]
    for index in sorted(range(8), key=lambda i: (-(scaled[i]-values[i]), i))[:255-sum(values)]:
        values[index] += 1
    return dict(zip((ch+"_q" for ch in CHANNELS), values))


def build_terrain(cells, grid, raw_root, manifest, config, cache_dir=None):
    """Build one bounded candidate; source/cache identities are caller-owned.

    Returns ({global_id: V2 fields + terrain_audit}, diagnostics). No cache files
    are written. Timings are diagnostics only and must stay outside content hash.
    """
    started = time.perf_counter()
    check_budget = config.get("_check_budget", lambda: None)
    check_budget()
    require(cells and len({c["global_id"] for c in cells}) == len(cells), "empty or duplicate candidate cells")
    rules = config.get("terrain_rules")
    require(isinstance(rules, dict), "configuration must contain loaded V2 terrain_rules")
    area_crs = config.get("terrain_area_crs", "EPSG:3035")
    area_definition = pyproj.CRS(area_crs)
    method = area_definition.coordinate_operation.method_name.lower() if area_definition.coordinate_operation else ""
    require(area_definition.is_projected and ("equal area" in method or "mollweide" in method)
            and all(axis.unit_name == "metre" for axis in area_definition.axis_info),
            "terrain area CRS must be a reviewed equal-area projection in metres")
    polys = [cell_geographic_polygon(c, grid, config.get("geometry_segment_max_m", 250.0)) for c in cells]
    domain = unary_union(polys)
    area_transform = pyproj.Transformer.from_crs("EPSG:4326", area_crs, always_xy=True)
    area_polys = [transform(area_transform.transform, p) for p in polys]
    water_geo, water_info = load_water(raw_root, manifest, domain.envelope)
    # Bbox clipping introduces long geographic edges. Densify those as well as
    # coastlines before projecting, so a straight projected chord cannot move a
    # crop boundary through otherwise valid coastal cells.
    shoreline_segment = config.get("shoreline_segment_max_degrees", .002)
    require(shoreline_segment > 0, "shoreline segment length must be positive")
    water_area = transform(area_transform.transform, shapely.segmentize(water_geo, shoreline_segment))
    diagnostics = {"version": VERSION, "conversion_policy": "candidate-esa-ghsl-gshhg-v1",
                   "area_crs": area_crs, "gshhg": water_info, "elevation": {},
                   "landcover_tiles": [], "auxiliary_arrays": [],
                   "built_source_units": "m2 of built-up surface per Mollweide cell",
                   "built_epoch": 2020, "built_status": "interpolated modern proxy",
                   "processed_flag_policy": "retain 0/1 quality; valid LCCS class is not discarded solely for flag0"}
    result = {}
    with contextlib.ExitStack() as stack, rasterio.Env(GDAL_PAM_ENABLED="NO", PROJ_NETWORK="OFF", GDAL_CACHEMAX=128_000_000):
        elevations = {}
        for statistic, variable in ELEVATION_VARIABLES.items():
            path = source_path(raw_root, manifest, f"gmted-{statistic}-15")
            dataset = stack.enter_context(rasterio.open(f'NETCDF:"{path.as_posix()}":{variable}'))
            diagnostics["elevation"][statistic] = inspect_elevation(dataset, statistic)
            elevations[statistic] = dataset
            for aux in ("lat_bnds", "lon_bnds"):
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore", rasterio.errors.NotGeoreferencedWarning)
                    with rasterio.open(f'NETCDF:"{path.as_posix()}":{aux}') as auxiliary:
                        require(auxiliary_coordinate_array(auxiliary), "unidentified GMTED auxiliary array")
                        sample = auxiliary.read(1, window=Window(0, 0, 2, 2))
                        require(np.isfinite(sample).all(), "invalid coordinate bound samples")
                        diagnostics["auxiliary_arrays"].append({"statistic": statistic, "variable": aux,
                            "classification": "proven CF coordinate bounds, retained without fabricated CRS",
                            "sample": sample.tolist()})
        mean = elevations["mean"]
        require(all(d.transform == mean.transform and d.crs == mean.crs for d in elevations.values()), "GMTED products not aligned")
        tiles = []
        for key, entry in sorted(manifest["assets"].items()):
            asset = entry["asset"]
            if asset["group"] != "landcover" or not key.endswith("-lccs_class"):
                continue
            # Use actual raster bounds; manifest bounds are only a cheap first pass.
            if not box(*asset["bbox"]).intersects(domain):
                continue
            dataset = stack.enter_context(rasterio.open(source_path(raw_root, manifest, key)))
            footprint = box(*dataset.bounds)
            if not footprint.intersects(domain):
                continue
            require(dataset.crs == mean.crs and dataset.nodata == 0, "ESA class CRS/NoData mismatch")
            flag_key = key[:-len("lccs_class")]+"processed_flag"
            flag = stack.enter_context(rasterio.open(source_path(raw_root, manifest, flag_key)))
            require(flag.transform == dataset.transform and flag.shape == dataset.shape and flag.nodata == 255,
                    "ESA quality grid mismatch")
            for previous, _, previous_footprint in tiles:
                require(footprint.intersection(previous_footprint).area < 1e-10, "overlapping ESA tile ownership")
                require(abs(dataset.transform.a-previous.transform.a) < 1e-14 and abs(dataset.transform.e-previous.transform.e) < 1e-14,
                        "ESA tile pixel sizes differ")
                offset = (dataset.transform.f-previous.transform.f)/dataset.transform.e
                require(abs(offset-round(offset)) < 1e-7, "ESA tile seam not aligned")
            tiles.append((dataset, flag, footprint))
            diagnostics["landcover_tiles"].append({"key": key, "bounds": list(dataset.bounds), "transform": list(dataset.transform)[:6]})
        require(tiles, "no intersecting land-cover tile")
        built_archive = source_path(raw_root, manifest, "ghs_built_s-2020-1000")
        with zipfile.ZipFile(built_archive) as archive:
            members = [n for n in archive.namelist() if n.endswith(".tif")]
        require(len(members) == 1, "ambiguous built-up raster")
        built = stack.enter_context(rasterio.open(f"/vsizip/{built_archive.as_posix()}/{members[0]}"))
        require(built.crs.to_string() == "ESRI:54009" and built.res == (1000, 1000) and built.nodata == 4294967295,
                "GHS built area metadata mismatch")
        built_transform = pyproj.Transformer.from_crs("EPSG:4326", built.crs, always_xy=True)
        for index, (source_cell, polygon, area_polygon) in enumerate(zip(cells, polys, area_polys)):
            if index % 100 == 0:
                check_budget()
            cell = dict(source_cell)
            # The copied V2 record is a grid contract, not candidate OSM input.
            cell.update(road_class=0, rail_class=0, river_class=0)
            total_area = area_polygon.area
            cover = {ch: 0.0 for ch in CHANNELS}
            classes, flag_fractions = collections.defaultdict(float), collections.defaultdict(float)
            coverage, unknown = 0.0, 0.0
            for dataset, flag, footprint in tiles:
                if not polygon.intersects(footprint):
                    continue
                values, valid, areas, _ = overlap_samples(dataset, polygon, area_crs)
                fractions, source_classes, covered, unidentified = class_fractions(values, valid, areas, total_area)
                for ch in CHANNELS:
                    cover[ch] += fractions[ch]
                for code, amount in source_classes.items():
                    classes[code] += amount
                coverage += covered
                unknown += unidentified
                fv, fm, fa, _ = overlap_samples(flag, polygon, area_crs)
                for value in sorted(set(fv[fm].astype(int))):
                    flag_fractions[str(value)] += float(fa[fm & (fv == value)].sum())/total_area
            require(abs(coverage-1) < 2e-6 and unknown < 1e-9,
                    f"land cover incomplete at {cell['global_id']}: coverage={coverage}, unknown={unknown}")
            # Tiny differences come from raster pixel corner approximation only.
            residual = 1.0-math.fsum(cover.values())
            cover[max(cover, key=cover.get)] += residual
            elevation_samples = {}
            for statistic, dataset in elevations.items():
                values, valid, areas, window = overlap_samples(dataset, polygon, area_crs)
                elevation_samples[statistic] = (values, valid, areas)
                require(float(areas[valid].sum())/total_area > .999998,
                        f"missing elevation at {cell['global_id']} ({statistic})")
            mv, mm, ma = elevation_samples["mean"]
            low, lm, _ = elevation_samples["minimum"]
            high, hm, _ = elevation_samples["maximum"]
            common = mm & lm & hm
            require(np.all(low[common] <= mv[common]) and np.all(mv[common] <= high[common]),
                    f"GMTED min/mean/max order violation at {cell['global_id']}")
            cell["elev_mean_m"] = float(np.sum(mv[mm]*ma[mm])/ma[mm].sum())
            cell["elev_min_m"], cell["elev_max_m"] = float(low[lm].min()), float(high[hm].max())
            cell["relief_m"] = cell["elev_max_m"]-cell["elev_min_m"]
            bv, bm, ba, _ = overlap_samples(built, polygon, built.crs)
            require(np.all((bv[bm] >= 0) & (bv[bm] <= 1_000_000)), "invalid GHSL built-up area")
            built_area = float(np.sum(bv[bm]*ba[bm]/1_000_000))
            moll_area = transform(built_transform.transform, polygon).area
            built_fraction = built_area/moll_area
            built_coverage = float(ba[bm].sum())/moll_area
            water_fraction = min(1.0, max(0.0, water_area.intersection(area_polygon).area/total_area))
            final, land_proxy = combine_cover(cover, water_fraction, built_fraction)
            cell.update({ch+"_fraction": final[ch] for ch in CHANNELS})
            cell.update(_quantized(final))
            cell["terrain_audit"] = {
                "area_m2": total_area, "landcover_source_fractions": dict(sorted(classes.items())),
                "landcover_coverage": coverage, "unknown_class_fraction": unknown,
                "processed_flag_fractions": dict(sorted(flag_fractions.items())),
                "source_channel_fractions": cover,
                "gshhg_water_fraction": water_fraction, "raster_water_fraction": cover["water"],
                "water_conflict_fraction": abs(water_fraction-cover["water"]),
                "gshhg_land_without_raster_land_proxy": land_proxy,
                "built_area_m2": built_area, "built_fraction": built_fraction, "built_coverage": built_coverage,
                "elevation_coverage": {k: float(a[m].sum())/total_area for k, (v, m, a) in elevation_samples.items()},
                "elevation_comparable_samples": int(common.sum()),
                "negative_mean_source_samples": int(np.sum(mv[mm] < 0)),
                "zero_mean_source_samples": int(np.sum(mv[mm] == 0)),
                "shoreline_policy": "GSHHG hierarchy overrides raster water; conditional observed land proportions",
            }
            result[cell["global_id"]] = cell
    classify(list(result.values()), rules)
    diagnostics.update({"cells": len(cells), "elapsed_seconds": time.perf_counter()-started,
        "terrain_counts": dict(sorted(collections.Counter(c["terrain_id"] for c in result.values()).items())),
        "minimum_landcover_coverage": min(c["terrain_audit"]["landcover_coverage"] for c in result.values()),
        "minimum_built_coverage": min(c["terrain_audit"]["built_coverage"] for c in result.values()),
        "water_conflict_area_m2": math.fsum(c["terrain_audit"]["water_conflict_fraction"]*c["terrain_audit"]["area_m2"] for c in result.values()),
        "water_conflict_metric": "sum of absolute per-cell water-area discrepancies; lower bound on spatial disagreement",
        "land_proxy_cells": [c["global_id"] for c in result.values() if c["terrain_audit"]["gshhg_land_without_raster_land_proxy"]],
        "negative_mean_source_samples": sum(c["terrain_audit"]["negative_mean_source_samples"] for c in result.values()),
        "zero_mean_source_samples": sum(c["terrain_audit"]["zero_mean_source_samples"] for c in result.values()),
        "elevation_sample_order_failures": 0, "cache_bytes_written": 0})
    check_budget()
    return result, diagnostics
