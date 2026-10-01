"""Read the current ECHMAP02 contract; never repartition or resize its grid."""
import importlib.util
import math
import struct
from pathlib import Path

import shapely
from shapely.geometry import Polygon
from pyproj import Transformer

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("ech_existing_audit", ROOT / "tools/validate_northern_italy.py")
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)
HEADER = struct.Struct('<8s10I11d64s64s')
CELL = struct.Struct('<5I16d16BI')


def read_grid(directory):
    raw = (directory / 'northern_italy.echmap').read_bytes()
    h = HEADER.unpack_from(raw)
    if h[:5] != (b'ECHMAP02', 2, 264, 168, 32):
        raise ValueError('Only the loaded V2 contract is supported')
    grid = dict(zip(audit.GRID_FIELDS, h[11:22]))
    grid.update(columns=h[5], rows=h[6], grid_id=h[22].rstrip(b'\0').decode(), hierarchy_id=h[23].rstrip(b'\0').decode())
    cells = [dict(zip(audit.CELL_FIELDS, CELL.unpack_from(raw, HEADER.size + i * CELL.size))) for i in range(h[7])]
    return grid, cells, raw


def projected_polygon(cell, grid):
    # The same exact integer vertex lattice used by the existing Python audit.
    side = grid['projected_micro_side_m']
    return Polygon([(grid['origin_x_m'] + u * math.sqrt(3) * side / 2,
                     grid['origin_y_m'] + v * side / 2) for u, v in audit.cell_vertices(cell)])


def grid_crs(grid):
    return f"+proj=merc +R={grid['earth_radius_m']} +lat_ts={grid['true_scale_latitude_deg']} +units=m +no_defs"


def polygons_in(cells, grid, target, segment=250):
    transformer = Transformer.from_crs(grid_crs(grid), target, always_xy=True)
    return [shapely.transform(shapely.segmentize(projected_polygon(c, grid), segment),
                              transformer.transform, interleaved=False) for c in cells]



def encode(cells, original):
    start = HEADER.size + len(cells)*CELL.size
    return original[:HEADER.size] + b''.join(CELL.pack(*(c[k] for k in audit.CELL_FIELDS)) for c in cells) + original[start:]
