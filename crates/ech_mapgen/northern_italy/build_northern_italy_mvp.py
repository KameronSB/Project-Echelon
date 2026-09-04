#!/usr/bin/env python3
"""
Project Echelon - Northern Italy MVP map compiler

Creates a 250 km x 250 km playable micro-hex map centred on:
    45.25 N, 9.25 E

The generated micro hexes are NOT a throwaway local grid. They are selected
from the proposed global Echelon lattice:

    projection: spherical Mercator
    true scale latitude: 50 deg N/S
    playable latitude band: 58 S .. 72 N
    global columns: 4,952
    micro projected side: ~2,999.952 m
    global rows: 2,814

Default macro grid:
    macro side = 4 x micro side
    macro columns = 1,238
    area ~= 16 micro cells per complete macro cell

Inputs are local files only. The compiler performs no network access.

Optional source inputs:
    --dem       Copernicus DEM GeoTIFF/VRT
    --clc       CORINE Land Cover 2018 100 m GeoTIFF
    --osm-gpkg  Geofabrik "free.gpkg" extract

Outputs:
    northern_italy.echmap              compact little-endian binary
    northern_italy_microhexes.csv      easy inspection/import/debug
    northern_italy_microhexes.geojson  debug geometry in WGS84
    northern_italy_macrohexes.geojson  macro debug geometry in WGS84
    northern_italy_metadata.json       projection/format/source metadata

Install:
    python -m pip install -r requirements_map_compiler.txt

Example:
    python build_northern_italy_mvp.py \
        --dem data/dem_northern_italy.vrt \
        --clc data/U2018_CLC2018_V2020_20u1.tif \
        --osm-gpkg data/nord-ovest-latest-free.gpkg \
        --out-dir generated/northern_italy

You can omit any GIS input while bringing up the game loader:
    python build_northern_italy_mvp.py --out-dir generated/northern_italy
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import struct
from collections import defaultdict
from pathlib import Path
from typing import Dict, Iterable, List, Mapping, Optional, Sequence, Tuple

import geopandas as gpd
import numpy as np
from pyproj import CRS, Transformer
from shapely.geometry import Polygon, box
from shapely.ops import transform as shapely_transform


# ---------------------------------------------------------------------------
# Final/global grid definition
# ---------------------------------------------------------------------------

EARTH_RADIUS_M = 6_371_008.8
TRUE_SCALE_LAT_DEG = 50.0
MIN_LAT_DEG = -58.0
MAX_LAT_DEG = 72.0
GLOBAL_COLS = 4_952

CENTER_LAT_DEG = 45.25
CENTER_LON_DEG = 9.25
REGION_WIDTH_M = 250_000.0
REGION_HEIGHT_M = 250_000.0

DEFAULT_MACRO_MULTIPLIER = 4

K0 = math.cos(math.radians(TRUE_SCALE_LAT_DEG))
WORLD_PROJECTED_WIDTH_M = 2.0 * math.pi * EARTH_RADIUS_M * K0

# Slightly adjusted from exactly 3 km so the 4,952 columns close perfectly
# at the longitude seam.
MICRO_SIDE_M = WORLD_PROJECTED_WIDTH_M / (GLOBAL_COLS * math.sqrt(3.0))
MICRO_WIDTH_M = math.sqrt(3.0) * MICRO_SIDE_M
MICRO_ROW_STEP_M = 1.5 * MICRO_SIDE_M
GLOBAL_X_MIN_M = -WORLD_PROJECTED_WIDTH_M / 2.0


def mercator_y(latitude_deg: float) -> float:
    phi = math.radians(latitude_deg)
    return EARTH_RADIUS_M * K0 * math.log(math.tan(math.pi / 4.0 + phi / 2.0))


GLOBAL_Y_MIN_M = mercator_y(MIN_LAT_DEG)
GLOBAL_Y_MAX_M = mercator_y(MAX_LAT_DEG)
GLOBAL_ROWS = math.floor(
    (GLOBAL_Y_MAX_M - GLOBAL_Y_MIN_M) / MICRO_ROW_STEP_M
) + 1

MERCATOR_CRS = CRS.from_proj4(
    f"+proj=merc +lat_ts={TRUE_SCALE_LAT_DEG} +lon_0=0 "
    f"+R={EARTH_RADIUS_M} +x_0=0 +y_0=0 +units=m +no_defs"
)

LOCAL_CRS = CRS.from_proj4(
    f"+proj=aeqd +lat_0={CENTER_LAT_DEG} +lon_0={CENTER_LON_DEG} "
    f"+R={EARTH_RADIUS_M} +x_0=0 +y_0=0 +units=m +no_defs"
)

WGS84 = CRS.from_epsg(4326)

LOCAL_TO_MERC = Transformer.from_crs(LOCAL_CRS, MERCATOR_CRS, always_xy=True)
MERC_TO_LOCAL = Transformer.from_crs(MERCATOR_CRS, LOCAL_CRS, always_xy=True)
MERC_TO_WGS84 = Transformer.from_crs(MERCATOR_CRS, WGS84, always_xy=True)


# ---------------------------------------------------------------------------
# Binary format
# ---------------------------------------------------------------------------

MAGIC = b"ECHMAP01"
VERSION = 1

# Header fields:
# magic[8]
# version, header_size, record_size,
# global_cols, global_rows, active_micro_count,
# macro_multiplier, macro_cols, macro_rows               -> 9 x u32
# centre_lat, centre_lon, width_m, height_m,
# micro_side_m, true_scale_lat, min_lat, max_lat,
# earth_radius_m                                         -> 9 x f64
HEADER = struct.Struct("<8sIIIIIIIIIddddddddd")

# Per-cell 32-byte record:
# global_id       u32
# macro_id        u32
# elev_mean       i16
# elev_min        i16
# elev_max        i16
# relief          u16
# built_q         u8
# cropland_q      u8
# forest_q        u8
# grass_shrub_q   u8
# wetland_q       u8
# water_q         u8
# bare_q          u8
# snow_q          u8
# road_class      u8
# rail_class      u8
# river_class     u8
# flags           u16
# padding         3 bytes
CELL_RECORD = struct.Struct("<IIhhhHBBBBBBBBBBBH3x")

assert CELL_RECORD.size == 32, CELL_RECORD.size


# Flags
FLAG_LAND = 1 << 0
FLAG_HILL = 1 << 1
FLAG_MOUNTAIN = 1 << 2
FLAG_FORESTED = 1 << 3
FLAG_URBAN = 1 << 4
FLAG_WETLAND = 1 << 5
FLAG_MAJOR_WATER = 1 << 6
FLAG_COASTAL_MIX = 1 << 7


# ---------------------------------------------------------------------------
# CORINE -> hybrid Echelon terrain channels
# ---------------------------------------------------------------------------

# Values are deliberately gameplay-oriented mixtures, not ecological truth.
# A CLC source class can contribute to more than one Echelon channel.
CLC_WEIGHTS: Dict[int, Dict[str, float]] = {
    # Artificial surfaces
    111: {"built": 1.00},
    112: {"built": 0.75, "grass_shrub": 0.25},
    121: {"built": 1.00},
    122: {"built": 0.90, "bare": 0.10},
    123: {"built": 0.90, "water": 0.10},
    124: {"built": 0.85, "grass_shrub": 0.15},
    131: {"bare": 0.85, "built": 0.15},
    132: {"bare": 0.80, "built": 0.20},
    133: {"bare": 0.75, "built": 0.25},
    141: {"grass_shrub": 0.65, "built": 0.35},
    142: {"grass_shrub": 0.70, "built": 0.30},

    # Agricultural areas
    211: {"cropland": 1.00},
    212: {"cropland": 1.00},
    213: {"cropland": 1.00},
    221: {"cropland": 1.00},
    222: {"cropland": 1.00},
    223: {"cropland": 1.00},
    231: {"grass_shrub": 1.00},
    241: {"cropland": 0.80, "grass_shrub": 0.20},
    242: {"cropland": 0.80, "grass_shrub": 0.20},
    243: {"cropland": 0.60, "grass_shrub": 0.40},
    244: {"cropland": 0.50, "forest": 0.50},

    # Forest/semi-natural
    311: {"forest": 1.00},
    312: {"forest": 1.00},
    313: {"forest": 1.00},
    321: {"grass_shrub": 1.00},
    322: {"grass_shrub": 1.00},
    323: {"grass_shrub": 0.80, "forest": 0.20},
    324: {"grass_shrub": 0.60, "forest": 0.40},
    331: {"bare": 1.00},
    332: {"bare": 1.00},
    333: {"bare": 0.70, "grass_shrub": 0.30},
    334: {"bare": 1.00},
    335: {"snow": 1.00},

    # Wetlands
    411: {"wetland": 1.00},
    412: {"wetland": 1.00},
    421: {"wetland": 0.80, "water": 0.20},
    422: {"wetland": 0.80, "water": 0.20},
    423: {"wetland": 0.80, "water": 0.20},

    # Water
    511: {"water": 1.00},
    512: {"water": 1.00},
    521: {"water": 1.00},
    522: {"water": 1.00},
    523: {"water": 1.00},
}

COVER_CHANNELS = (
    "built",
    "cropland",
    "forest",
    "grass_shrub",
    "wetland",
    "water",
    "bare",
    "snow",
)


# ---------------------------------------------------------------------------
# Geometry/grid helpers
# ---------------------------------------------------------------------------

def make_pointy_hex(cx: float, cy: float, side_m: float) -> Polygon:
    # Pointy-top: vertices at 30, 90, 150, ... degrees.
    pts = []
    for i in range(6):
        angle = math.radians(30.0 + 60.0 * i)
        pts.append((cx + side_m * math.cos(angle),
                    cy + side_m * math.sin(angle)))
    return Polygon(pts)


def cube_round_axial(qf: float, rf: float) -> Tuple[int, int]:
    xf = qf
    zf = rf
    yf = -xf - zf

    rx = round(xf)
    ry = round(yf)
    rz = round(zf)

    dx = abs(rx - xf)
    dy = abs(ry - yf)
    dz = abs(rz - zf)

    if dx > dy and dx > dz:
        rx = -ry - rz
    elif dy > dz:
        ry = -rx - rz
    else:
        rz = -rx - ry

    return int(rx), int(rz)


def projected_point_to_macro(
    x_m: float,
    y_m: float,
    macro_multiplier: int,
) -> Tuple[int, int, int]:
    macro_side = MICRO_SIDE_M * macro_multiplier
    macro_cols = GLOBAL_COLS // macro_multiplier

    xr = x_m - GLOBAL_X_MIN_M
    yr = y_m - GLOBAL_Y_MIN_M

    qf = ((math.sqrt(3.0) / 3.0) * xr - (1.0 / 3.0) * yr) / macro_side
    rf = ((2.0 / 3.0) * yr) / macro_side
    q, r = cube_round_axial(qf, rf)

    # axial -> odd-r offset
    col = q + (r - (r & 1)) // 2
    col %= macro_cols

    macro_id = r * macro_cols + col
    return r, col, macro_id


def macro_center(row: int, col: int, macro_multiplier: int) -> Tuple[float, float]:
    side = MICRO_SIDE_M * macro_multiplier
    width = math.sqrt(3.0) * side
    cy = GLOBAL_Y_MIN_M + 1.5 * side * row
    cx = GLOBAL_X_MIN_M + width * (col + 0.5 * (row & 1))
    return cx, cy


def build_region_crop() -> Tuple[Polygon, Polygon]:
    local_square = box(
        -REGION_WIDTH_M / 2.0,
        -REGION_HEIGHT_M / 2.0,
        REGION_WIDTH_M / 2.0,
        REGION_HEIGHT_M / 2.0,
    )
    merc_square = shapely_transform(LOCAL_TO_MERC.transform, local_square)
    return local_square, merc_square


def build_micro_grid(macro_multiplier: int) -> gpd.GeoDataFrame:
    local_square, merc_square = build_region_crop()
    minx, miny, maxx, maxy = merc_square.bounds

    row0 = max(0, math.floor((miny - GLOBAL_Y_MIN_M) / MICRO_ROW_STEP_M) - 2)
    row1 = min(
        GLOBAL_ROWS - 1,
        math.ceil((maxy - GLOBAL_Y_MIN_M) / MICRO_ROW_STEP_M) + 2,
    )

    records = []
    polygons = []

    for row in range(row0, row1 + 1):
        cy = GLOBAL_Y_MIN_M + row * MICRO_ROW_STEP_M
        shift = 0.5 * MICRO_WIDTH_M if (row & 1) else 0.0

        col0 = math.floor(
            (minx - GLOBAL_X_MIN_M - shift) / MICRO_WIDTH_M
        ) - 2
        col1 = math.ceil(
            (maxx - GLOBAL_X_MIN_M - shift) / MICRO_WIDTH_M
        ) + 2

        for unwrapped_col in range(col0, col1 + 1):
            cx = GLOBAL_X_MIN_M + unwrapped_col * MICRO_WIDTH_M + shift
            lx, ly = MERC_TO_LOCAL.transform(cx, cy)

            # Centre-in-square rule gives a deterministic, nearly exact
            # 250 km x 250 km playable extent with a jagged hex boundary.
            if not (
                -REGION_WIDTH_M / 2.0 <= lx <= REGION_WIDTH_M / 2.0
                and -REGION_HEIGHT_M / 2.0 <= ly <= REGION_HEIGHT_M / 2.0
            ):
                continue

            col = unwrapped_col % GLOBAL_COLS
            global_id = row * GLOBAL_COLS + col
            macro_row, macro_col, macro_id = projected_point_to_macro(
                cx, cy, macro_multiplier
            )
            lon, lat = MERC_TO_WGS84.transform(cx, cy)

            records.append({
                "global_id": global_id,
                "row": row,
                "col": col,
                "macro_id": macro_id,
                "macro_row": macro_row,
                "macro_col": macro_col,
                "center_x_m": cx,
                "center_y_m": cy,
                "longitude": lon,
                "latitude": lat,
            })
            polygons.append(make_pointy_hex(cx, cy, MICRO_SIDE_M))

    gdf = gpd.GeoDataFrame(records, geometry=polygons, crs=MERCATOR_CRS)
    gdf.sort_values("global_id", inplace=True)
    gdf.reset_index(drop=True, inplace=True)

    if gdf["global_id"].duplicated().any():
        raise RuntimeError("Duplicate global HexId generated.")

    return gdf


def build_parent_macro_grid(
    micro_gdf: gpd.GeoDataFrame,
    macro_multiplier: int,
) -> gpd.GeoDataFrame:
    parent_rows = (
        micro_gdf[["macro_id", "macro_row", "macro_col"]]
        .drop_duplicates()
        .sort_values("macro_id")
    )

    records = []
    geoms = []
    side = MICRO_SIDE_M * macro_multiplier

    for row in parent_rows.itertuples(index=False):
        cx, cy = macro_center(int(row.macro_row), int(row.macro_col), macro_multiplier)
        lon, lat = MERC_TO_WGS84.transform(cx, cy)
        records.append({
            "macro_id": int(row.macro_id),
            "macro_row": int(row.macro_row),
            "macro_col": int(row.macro_col),
            "center_x_m": cx,
            "center_y_m": cy,
            "longitude": lon,
            "latitude": lat,
        })
        geoms.append(make_pointy_hex(cx, cy, side))

    return gpd.GeoDataFrame(records, geometry=geoms, crs=MERCATOR_CRS)


# ---------------------------------------------------------------------------
# Raster ingestion
# ---------------------------------------------------------------------------

def raster_stats_in_source_crs(
    hexes_merc: gpd.GeoDataFrame,
    raster_path: Path,
    stats: Optional[Sequence[str]] = None,
    categorical: bool = False,
) -> List[dict]:
    import rasterio
    from rasterstats import zonal_stats

    with rasterio.open(raster_path) as src:
        if src.crs is None:
            raise RuntimeError(f"Raster has no CRS: {raster_path}")
        zones = hexes_merc.to_crs(src.crs)

        return zonal_stats(
            zones.geometry,
            str(raster_path),
            stats=list(stats or []),
            categorical=categorical,
            nodata=src.nodata,
            all_touched=True,
        )


def apply_dem(hexes: gpd.GeoDataFrame, dem_path: Optional[Path]) -> None:
    if dem_path is None:
        hexes["elev_mean_m"] = 0
        hexes["elev_min_m"] = 0
        hexes["elev_max_m"] = 0
        hexes["relief_m"] = 0
        return

    print(f"[DEM] {dem_path}")
    stats = raster_stats_in_source_crs(
        hexes, dem_path, stats=("mean", "min", "max"), categorical=False
    )

    means = []
    mins = []
    maxs = []
    reliefs = []

    for s in stats:
        mean_v = s.get("mean")
        min_v = s.get("min")
        max_v = s.get("max")

        if mean_v is None or min_v is None or max_v is None:
            means.append(0)
            mins.append(0)
            maxs.append(0)
            reliefs.append(0)
            continue

        mn = int(round(min_v))
        mx = int(round(max_v))
        av = int(round(mean_v))
        means.append(max(-32768, min(32767, av)))
        mins.append(max(-32768, min(32767, mn)))
        maxs.append(max(-32768, min(32767, mx)))
        reliefs.append(max(0, min(65535, mx - mn)))

    hexes["elev_mean_m"] = means
    hexes["elev_min_m"] = mins
    hexes["elev_max_m"] = maxs
    hexes["relief_m"] = reliefs


def clc_counts_to_channels(category_counts: Mapping) -> Dict[str, int]:
    totals: Dict[str, float] = {name: 0.0 for name in COVER_CHANNELS}

    cleaned_counts: Dict[int, float] = {}
    for raw_code, raw_count in category_counts.items():
        try:
            code = int(raw_code)
            count = float(raw_count)
        except (TypeError, ValueError):
            continue
        if count <= 0:
            continue
        cleaned_counts[code] = cleaned_counts.get(code, 0.0) + count

    total_pixels = sum(cleaned_counts.values())
    if total_pixels <= 0:
        return {name: 0 for name in COVER_CHANNELS}

    for code, count in cleaned_counts.items():
        weights = CLC_WEIGHTS.get(code)
        if not weights:
            continue
        for channel, weight in weights.items():
            totals[channel] += count * weight

    return {
        channel: max(0, min(255, int(round(255.0 * value / total_pixels))))
        for channel, value in totals.items()
    }


def apply_clc(hexes: gpd.GeoDataFrame, clc_path: Optional[Path]) -> None:
    for channel in COVER_CHANNELS:
        hexes[f"{channel}_q"] = 0

    if clc_path is None:
        return

    print(f"[CLC] {clc_path}")
    stats = raster_stats_in_source_crs(
        hexes, clc_path, categorical=True
    )

    rows = [clc_counts_to_channels(s) for s in stats]
    for channel in COVER_CHANNELS:
        hexes[f"{channel}_q"] = [row[channel] for row in rows]


# ---------------------------------------------------------------------------
# Vector / infrastructure ingestion
# ---------------------------------------------------------------------------

def find_layer(gpkg: Path, keywords: Sequence[str]) -> Optional[str]:
    import pyogrio

    layers = pyogrio.list_layers(gpkg)
    names = [str(row[0]) for row in layers]
    lower_names = [(name, name.lower()) for name in names]

    for keyword in keywords:
        key = keyword.lower()
        for original, lowered in lower_names:
            if key in lowered:
                return original
    return None


def read_gpkg_layer_crop(
    gpkg: Path,
    layer: str,
    merc_crop: Polygon,
) -> gpd.GeoDataFrame:
    import pyogrio

    info = pyogrio.read_info(gpkg, layer=layer)
    source_crs = CRS.from_user_input(info["crs"])
    to_source = Transformer.from_crs(MERCATOR_CRS, source_crs, always_xy=True)
    source_crop = shapely_transform(to_source.transform, merc_crop)

    gdf = gpd.read_file(
        gpkg,
        layer=layer,
        bbox=source_crop.bounds,
        engine="pyogrio",
    )
    if gdf.empty:
        return gdf
    return gdf.to_crs(MERCATOR_CRS)


def classify_road(row) -> int:
    text = " ".join(
        str(row.get(k, "")).lower()
        for k in ("fclass", "highway", "type", "class")
    )
    if any(k in text for k in ("motorway", "trunk")):
        return 4
    if "primary" in text:
        return 3
    if "secondary" in text:
        return 2
    return 1


def classify_rail(row) -> int:
    text = " ".join(
        str(row.get(k, "")).lower()
        for k in ("fclass", "railway", "type", "class")
    )
    if "rail" in text:
        return 2
    return 1


def classify_river(row) -> int:
    text = " ".join(
        str(row.get(k, "")).lower()
        for k in ("fclass", "waterway", "type", "class")
    )
    if "river" in text:
        return 3
    if "canal" in text:
        return 2
    return 1


def burn_vector_class(
    hexes: gpd.GeoDataFrame,
    features: gpd.GeoDataFrame,
    classifier,
    output_column: str,
) -> None:
    hexes[output_column] = 0
    if features.empty:
        return

    features = features.copy()
    features["_grade"] = [
        max(0, min(255, int(classifier(row))))
        for _, row in features.iterrows()
    ]

    left = hexes[["geometry"]].copy()
    joined = gpd.sjoin(
        left,
        features[["geometry", "_grade"]],
        how="left",
        predicate="intersects",
    )

    grades = joined.groupby(joined.index)["_grade"].max().fillna(0).astype(np.uint8)
    hexes.loc[grades.index, output_column] = grades.values


def apply_osm(hexes: gpd.GeoDataFrame, gpkg_path: Optional[Path]) -> None:
    for col in ("road_class", "rail_class", "river_class"):
        hexes[col] = 0

    if gpkg_path is None:
        return

    print(f"[OSM] {gpkg_path}")
    _, merc_crop = build_region_crop()

    specs = (
        ("road_class", ("roads", "road"), classify_road),
        ("rail_class", ("railways", "railway", "rail"), classify_rail),
        ("river_class", ("waterways", "waterway"), classify_river),
    )

    for output_col, keywords, classifier in specs:
        layer = find_layer(gpkg_path, keywords)
        if layer is None:
            print(f"  warning: no layer found for {output_col}")
            continue

        print(f"  {output_col}: layer={layer}")
        features = read_gpkg_layer_crop(gpkg_path, layer, merc_crop)
        burn_vector_class(hexes, features, classifier, output_col)


# ---------------------------------------------------------------------------
# Derived gameplay tags
# ---------------------------------------------------------------------------

def derive_flags(hexes: gpd.GeoDataFrame) -> None:
    flags = []

    for row in hexes.itertuples(index=False):
        f = 0

        water = int(row.water_q)
        forest = int(row.forest_q)
        built = int(row.built_q)
        wetland = int(row.wetland_q)
        elev = int(row.elev_mean_m)
        relief = int(row.relief_m)

        if water < 230:
            f |= FLAG_LAND

        if relief >= 500 or elev >= 1200:
            f |= FLAG_MOUNTAIN
        elif relief >= 180 or elev >= 450:
            f |= FLAG_HILL

        if forest >= 64:
            f |= FLAG_FORESTED
        if built >= 32:
            f |= FLAG_URBAN
        if wetland >= 32:
            f |= FLAG_WETLAND
        if water >= 128:
            f |= FLAG_MAJOR_WATER

        # CLC mixing at the 3 km cell scale is enough for a useful MVP
        # coast indicator. A later compiler can derive coastline topology
        # from vector coastlines instead.
        if 10 <= water <= 220:
            f |= FLAG_COASTAL_MIX

        flags.append(f)

    hexes["flags"] = flags


# ---------------------------------------------------------------------------
# Output
# ---------------------------------------------------------------------------

def write_csv(hexes: gpd.GeoDataFrame, path: Path) -> None:
    fields = [
        "global_id", "row", "col",
        "macro_id", "macro_row", "macro_col",
        "longitude", "latitude",
        "center_x_m", "center_y_m",
        "elev_mean_m", "elev_min_m", "elev_max_m", "relief_m",
        "built_q", "cropland_q", "forest_q", "grass_shrub_q",
        "wetland_q", "water_q", "bare_q", "snow_q",
        "road_class", "rail_class", "river_class",
        "flags",
    ]

    with path.open("w", newline="", encoding="utf-8") as f:
        writer = csv.DictWriter(f, fieldnames=fields)
        writer.writeheader()
        for _, row in hexes.iterrows():
            writer.writerow({field: row[field] for field in fields})


def write_binary(
    hexes: gpd.GeoDataFrame,
    path: Path,
    macro_multiplier: int,
) -> None:
    macro_cols = GLOBAL_COLS // macro_multiplier
    macro_side = MICRO_SIDE_M * macro_multiplier
    macro_rows = math.floor(
        (GLOBAL_Y_MAX_M - GLOBAL_Y_MIN_M) / (1.5 * macro_side)
    ) + 1

    header_size = HEADER.size

    with path.open("wb") as f:
        f.write(HEADER.pack(
            MAGIC,
            VERSION,
            header_size,
            CELL_RECORD.size,
            GLOBAL_COLS,
            GLOBAL_ROWS,
            len(hexes),
            macro_multiplier,
            macro_cols,
            macro_rows,
            CENTER_LAT_DEG,
            CENTER_LON_DEG,
            REGION_WIDTH_M,
            REGION_HEIGHT_M,
            MICRO_SIDE_M,
            TRUE_SCALE_LAT_DEG,
            MIN_LAT_DEG,
            MAX_LAT_DEG,
            EARTH_RADIUS_M,
        ))

        for row in hexes.itertuples(index=False):
            f.write(CELL_RECORD.pack(
                int(row.global_id),
                int(row.macro_id),
                int(row.elev_mean_m),
                int(row.elev_min_m),
                int(row.elev_max_m),
                int(row.relief_m),
                int(row.built_q),
                int(row.cropland_q),
                int(row.forest_q),
                int(row.grass_shrub_q),
                int(row.wetland_q),
                int(row.water_q),
                int(row.bare_q),
                int(row.snow_q),
                int(row.road_class),
                int(row.rail_class),
                int(row.river_class),
                int(row.flags),
            ))


def write_geojson(gdf: gpd.GeoDataFrame, path: Path) -> None:
    # GeoJSON in lon/lat is convenient for QGIS and visual checks.
    gdf.to_crs(WGS84).to_file(path, driver="GeoJSON", engine="pyogrio")


def write_metadata(
    hexes: gpd.GeoDataFrame,
    macros: gpd.GeoDataFrame,
    path: Path,
    macro_multiplier: int,
    args,
) -> None:
    physical_side_at_center_m = (
        MICRO_SIDE_M
        * math.cos(math.radians(CENTER_LAT_DEG))
        / math.cos(math.radians(TRUE_SCALE_LAT_DEG))
    )
    physical_area_at_center_km2 = (
        3.0 * math.sqrt(3.0) / 2.0
        * (physical_side_at_center_m / 1000.0) ** 2
    )

    meta = {
        "format": "ECHMAP01",
        "version": VERSION,
        "region": {
            "name": "Northern Italy MVP",
            "centre_latitude_deg": CENTER_LAT_DEG,
            "centre_longitude_deg": CENTER_LON_DEG,
            "width_m": REGION_WIDTH_M,
            "height_m": REGION_HEIGHT_M,
            "active_micro_hexes": int(len(hexes)),
            "parent_macro_hexes": int(len(macros)),
        },
        "global_grid": {
            "projection": "spherical Mercator",
            "earth_radius_m": EARTH_RADIUS_M,
            "true_scale_latitude_deg": TRUE_SCALE_LAT_DEG,
            "minimum_latitude_deg": MIN_LAT_DEG,
            "maximum_latitude_deg": MAX_LAT_DEG,
            "columns": GLOBAL_COLS,
            "rows": GLOBAL_ROWS,
            "projected_micro_side_m": MICRO_SIDE_M,
            "micro_side_at_region_centre_m": physical_side_at_center_m,
            "micro_area_at_region_centre_km2": physical_area_at_center_km2,
        },
        "macro_grid": {
            "side_multiplier": macro_multiplier,
            "columns": GLOBAL_COLS // macro_multiplier,
            "projected_side_m": MICRO_SIDE_M * macro_multiplier,
            "area_ratio_vs_micro": macro_multiplier ** 2,
            "note": (
                "parent_macro_hexes includes partial macro cells around the "
                "250 km regional boundary so every active micro cell has a parent."
            ),
        },
        "binary": {
            "header_size_bytes": HEADER.size,
            "record_size_bytes": CELL_RECORD.size,
            "endianness": "little",
        },
        "sources": {
            "dem": str(args.dem) if args.dem else None,
            "clc": str(args.clc) if args.clc else None,
            "osm_gpkg": str(args.osm_gpkg) if args.osm_gpkg else None,
        },
        "warning": (
            "CORINE 2018 and current OSM are modern data. For a historical "
            "scenario, retain physical terrain but replace/correct infrastructure "
            "and urbanisation with scenario-era overlays."
        ),
    }

    path.write_text(json.dumps(meta, indent=2), encoding="utf-8")


def validate_macro_multiplier(value: int) -> int:
    if value <= 0:
        raise ValueError("macro multiplier must be > 0")
    if GLOBAL_COLS % value != 0:
        raise ValueError(
            f"macro multiplier {value} does not divide global column count "
            f"{GLOBAL_COLS}; use a divisor such as 2, 4, or 8."
        )
    return value


def parse_args():
    p = argparse.ArgumentParser()
    p.add_argument("--dem", type=Path, default=None,
                   help="Local Copernicus DEM GeoTIFF or GDAL VRT")
    p.add_argument("--clc", type=Path, default=None,
                   help="Local CORINE Land Cover 2018 raster GeoTIFF")
    p.add_argument("--osm-gpkg", type=Path, default=None,
                   help="Local Geofabrik free.gpkg extract")
    p.add_argument("--out-dir", type=Path, required=True)
    p.add_argument(
        "--macro-multiplier",
        type=int,
        default=DEFAULT_MACRO_MULTIPLIER,
        help="Macro side / micro side. Recommended global-safe values: 2, 4, 8.",
    )
    return p.parse_args()


def main() -> None:
    args = parse_args()
    macro_multiplier = validate_macro_multiplier(args.macro_multiplier)

    for maybe_path in (args.dem, args.clc, args.osm_gpkg):
        if maybe_path is not None and not maybe_path.exists():
            raise FileNotFoundError(maybe_path)

    args.out_dir.mkdir(parents=True, exist_ok=True)

    print("Building Echelon Northern Italy MVP grid...")
    print(f"  global grid: {GLOBAL_COLS} x {GLOBAL_ROWS}")
    print(f"  projected micro side: {MICRO_SIDE_M:.3f} m")
    print(f"  macro side multiplier: {macro_multiplier}")

    hexes = build_micro_grid(macro_multiplier)
    print(f"  active micro hexes: {len(hexes):,}")

    apply_dem(hexes, args.dem)
    apply_clc(hexes, args.clc)
    apply_osm(hexes, args.osm_gpkg)
    derive_flags(hexes)

    macros = build_parent_macro_grid(hexes, macro_multiplier)
    print(f"  parent macro hexes: {len(macros):,}")

    binary_path = args.out_dir / "northern_italy.echmap"
    csv_path = args.out_dir / "northern_italy_microhexes.csv"
    micro_geojson_path = args.out_dir / "northern_italy_microhexes.geojson"
    macro_geojson_path = args.out_dir / "northern_italy_macrohexes.geojson"
    metadata_path = args.out_dir / "northern_italy_metadata.json"

    write_binary(hexes, binary_path, macro_multiplier)
    write_csv(hexes, csv_path)
    write_geojson(hexes, micro_geojson_path)
    write_geojson(macros, macro_geojson_path)
    write_metadata(hexes, macros, metadata_path, macro_multiplier, args)

    print("Done:")
    print(f"  {binary_path}")
    print(f"  {csv_path}")
    print(f"  {micro_geojson_path}")
    print(f"  {macro_geojson_path}")
    print(f"  {metadata_path}")
    print()
    print("Important: the game should load .echmap only; GeoJSON/CSV are debug outputs.")


if __name__ == "__main__":
    main()
