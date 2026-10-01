"""Modern counts, country portions and named points; no population gameplay.

GHSL R2023A POP is inhabitants per source pixel (not density). Counts are
uniformly allocated within each source pixel in its equal-area Mollweide CRS.
Geometric hex edges are densified before projection; NoData stays unknown.
"""
import collections
import hashlib
import io
import json
import math
from pathlib import Path
import time
import tempfile
import zipfile

import fiona
import numpy as np
import rasterio
import shapely
from shapely.geometry import Point, shape
from pyproj import Transformer

from .candidate_grid import polygons_in, grid_crs
from .candidate_terrain import _window, source_path

METHOD = 'mollweide-overlap-v1'


def _valid_sha256(value):
    return (isinstance(value, str) and len(value) == 64
            and all(character in '0123456789abcdefABCDEF' for character in value))


def allocate(dataset, polygon):
    """Return count, valid area, total area; never normalise away missing area."""
    if polygon.is_empty:
        return 0.0, 0.0, 0.0
    if dataset.transform.b or dataset.transform.d or dataset.transform.a <= 0 or dataset.transform.e >= 0:
        raise ValueError('Unsupported population pixel orientation')
    win = _window(dataset, polygon.bounds)
    if win is None:
        return 0.0, 0.0, polygon.area
    data = dataset.read(1, window=win, masked=True)
    rows, cols = np.indices(data.shape)
    transform = dataset.window_transform(win)
    x = transform.c + cols.ravel()*transform.a
    y = transform.f + rows.ravel()*transform.e
    pixels = shapely.box(x, y+transform.e, x+transform.a, y)
    areas = shapely.area(shapely.intersection(pixels, polygon))
    values = np.asarray(data).ravel()
    valid = ~np.ma.getmaskarray(data).ravel() & np.isfinite(values)
    if np.any(values[valid] < 0):
        raise ValueError('Negative valid GHS population count')
    pixel_area = abs(transform.a*transform.e)
    return (math.fsum((values[valid]*areas[valid]/pixel_area).tolist()),
            math.fsum(areas[valid].tolist()), polygon.area)


def rounded_counts(values):
    """Merge all chunks before rounding; stable IDs break largest-remainder ties."""
    values = dict(sorted(values.items()))
    if any(not math.isfinite(v) or v < 0 for v in values.values()):
        raise ValueError('Invalid count')
    result = {key: math.floor(v) for key, v in values.items()}
    remainder = math.floor(math.fsum(values.values())+.5)-sum(result.values())
    for key in sorted(values, key=lambda k: (-(values[k]-result[k]), k))[:remainder]:
        result[key] += 1
    return result


def historical_factors(targets, totals):
    """Explicit sourced full-territory denominators; an empty table means unavailable."""
    factors = {}
    for target in targets:
        required = ('country','year','population','source_reference','territory_id','mask_sha256','modern_epoch')
        if any(k not in target or target[k] in ('', None) for k in required):
            raise ValueError('Incomplete historical target provenance')
        country = target['country']
        total = totals.get(country)
        required_total = ('territory_id','mask_sha256','source_sha256','modern_epoch',
                          'population','scope','method','valid_fraction')
        if not isinstance(total, dict) or any(k not in total for k in required_total):
            raise ValueError('Incomplete full-territory denominator provenance')
        if not _valid_sha256(target['mask_sha256']) or not _valid_sha256(total['mask_sha256']) or not _valid_sha256(total['source_sha256']):
            raise ValueError('Invalid source or territory mask checksum')
        coverage = total['valid_fraction']
        if isinstance(coverage, bool) or not isinstance(coverage, (int, float)) or not math.isfinite(coverage) or coverage != 1.0:
            raise ValueError('Full-territory denominator coverage must be complete')
        if country in factors or target['modern_epoch'] != 2020 or not isinstance(target['year'], int) or not 1 <= target['year'] <= 2020 or not math.isfinite(target['population']) or target['population'] <= 0:
            raise ValueError('Duplicate/invalid target')
        if any(total[k] != target[k] for k in ('territory_id','mask_sha256','modern_epoch')):
            raise ValueError('Historical target and denominator territories differ')
        if total['scope'] != 'full_matching_territory' or not math.isfinite(total['population']) or total['population'] <= 0 or total['method'] != METHOD:
            raise ValueError('Denominator is not a valid full matching territory')
        factors[country] = target['population']/total['population']
    return factors


def scale_contributions(contributions, factors):
    return {gid: math.fsum(v*factors[country] for country, v in sorted(parts.items()))
            for gid, parts in sorted(contributions.items())}


def full_country_total(dataset, territory, source_sha256, mask_sha256, territory_id, cache_dir, check):
    """Reusable bounded full-territory denominator; no worldwide hexes required.

    Invoked only with reviewed targets. Chunk rows in source coordinates and
    account disjoint strips once, allowing totals for large country masks.
    """
    if not _valid_sha256(source_sha256) or not _valid_sha256(mask_sha256) or not isinstance(territory_id, str) or not territory_id:
        raise ValueError('Invalid source or territory mask identity')
    if territory.is_empty:
        raise ValueError('Full territory outside population coverage')
    identity = dict(source_sha256=source_sha256, mask_sha256=mask_sha256,
                    territory_id=territory_id, method=METHOD, modern_epoch=2020)
    key = hashlib.sha256(json.dumps(identity, sort_keys=True).encode()).hexdigest()
    path = Path(cache_dir)/('country-total-'+key+'.json')
    if path.exists():
        result = json.loads(path.read_text())
        if all(result.get(k) == v for k, v in identity.items()) and result.get('scope') == 'full_matching_territory' and isinstance(result.get('population'), (int, float)) and math.isfinite(result['population']) and result['population'] > 0 and type(result.get('valid_fraction')) is float and result['valid_fraction'] == 1.0:
            return result
        raise ValueError('Country cache identity mismatch')
    win = _window(dataset, territory.bounds)
    if win is None:
        raise ValueError('Full territory outside population coverage')
    counts = []
    valid_areas = []
    for row in range(int(win.row_off), int(win.row_off+win.height), 128):
        check()
        top = dataset.transform.f + row*dataset.transform.e
        bottom = dataset.transform.f + min(row+128, int(win.row_off+win.height))*dataset.transform.e
        strip = shapely.box(territory.bounds[0], bottom, territory.bounds[2], top)
        count, valid_area, _ = allocate(dataset, territory.intersection(strip))
        counts.append(count)
        valid_areas.append(valid_area)
    if abs(math.fsum(valid_areas)-territory.area) > max(1e-5,territory.area*1e-9):
        raise ValueError('Full territory population coverage incomplete; NoData cannot supply a denominator')
    population = math.fsum(counts)
    if not math.isfinite(population) or population <= 0:
        raise ValueError('Full territory has no valid positive population denominator')
    result = dict(identity, population=population, scope='full_matching_territory',valid_fraction=1.0)
    check()
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(prefix=path.name+'.',suffix='.partial',dir=path.parent,delete=False) as stream:
        temporary = Path(stream.name)
        stream.write(json.dumps(result, sort_keys=True).encode('utf-8'))
    check()
    temporary.replace(path)
    return result


def read_countries(raw_root, manifest, bounds):
    path = source_path(raw_root, manifest, 'naturalearth-countries')
    transformer = Transformer.from_crs('EPSG:4326', 'ESRI:54009', always_xy=True)
    with fiona.open('zip://'+path.as_posix()) as source:
        countries = {}
        for feature in source.filter(bbox=bounds):
            geom = shape(feature['geometry'])
            if not geom.is_valid:
                raise ValueError('Invalid source country geometry')
            iso = feature['properties']['ADM0_A3']
            countries[iso] = shapely.transform(shapely.segmentize(geom, .01), transformer.transform, interleaved=False)
    return dict(sorted(countries.items()))


def assign_settlements(cells, grid, raw_root, manifest):
    polygons = polygons_in(cells, grid, grid_crs(grid))
    tree = shapely.STRtree(polygons)
    transform = Transformer.from_crs('EPSG:4326', grid_crs(grid), always_xy=True)
    path = source_path(raw_root, manifest, 'geonames-cities500')
    result = []
    with zipfile.ZipFile(path) as archive:
        with io.TextIOWrapper(archive.open('cities500.txt'), encoding='utf-8') as rows:
            for line in rows:
                f = line.rstrip('\n').split('\t')
                if len(f) != 19:
                    raise ValueError('Unexpected GeoNames schema')
                lon, lat = float(f[5]), float(f[4])
                point = Point(*transform.transform(lon, lat))
                matches = tree.query(point, predicate='intersects')
                if not len(matches) or f[6] != 'P':
                    continue
                cell = min((cells[int(i)] for i in matches), key=lambda c: c['global_id'])
                result.append(dict(geoname_id=int(f[0]), global_id=cell['global_id'], name=f[1], ascii_name=f[2],
                    alternate_names=sorted(set(f[3].split(','))-{''}), longitude=lon, latitude=lat,
                    country_code=f[8], feature_code=f[7], source_population_for_label_rank=int(f[14])))
    result.sort(key=lambda p: p['geoname_id'])
    if len({p['geoname_id'] for p in result}) != len(result):
        raise ValueError('Duplicate settlement ID')
    return result


def build_population(cells, grid, raw_root, manifest, config, cache_dir):
    started = time.perf_counter()
    check = config.get('_check_budget', lambda: None)
    polygons = polygons_in(cells, grid, 'ESRI:54009', config['geometry_segment_max_m'])
    domain = shapely.union_all(polygons)
    geographic = polygons_in(cells, grid, 'EPSG:4326')
    bounds = shapely.union_all(geographic).bounds
    countries = read_countries(raw_root, manifest, bounds)
    settlements = assign_settlements(cells, grid, raw_root, manifest)
    by_cell = collections.defaultdict(list)
    for place in settlements:
        by_cell[place['global_id']].append(place)
    path = source_path(raw_root, manifest, 'ghs_pop-2020-1000')
    with zipfile.ZipFile(path) as archive:
        members = [n for n in archive.namelist() if n.endswith('.tif')]
    if len(members) != 1:
        raise ValueError('Ambiguous GHS POP raster')
    uri = 'zip://'+path.as_posix()+'!'+members[0]
    result, counts = [], {}
    with rasterio.open(uri) as source:
        if source.crs.to_string() != 'ESRI:54009' or source.res != (1000.,1000.) or source.scales != (1.,) or source.offsets != (0.,) or source.nodata != -200:
            raise ValueError('Unsupported population grid/units transform')
        for index, (cell, polygon) in enumerate(zip(cells, polygons)):
            if index % 100 == 0:
                check()
            count, valid_area, area = allocate(source, polygon)
            counts[cell['global_id']] = count
            parts, covered = {}, shapely.GeometryCollection()
            for iso, country in countries.items():
                portion = polygon.intersection(country).difference(covered)
                if portion.is_empty:
                    continue
                parts[iso] = allocate(source, portion)[0]
                covered = covered.union(portion)
            remainder = polygon.difference(covered)
            if not remainder.is_empty:
                parts['UNASSIGNED'] = allocate(source, remainder)[0]
            if abs(math.fsum(parts.values())-count) > max(1e-6,count*1e-9):
                raise ValueError('Country population portions fail conservation')
            places = by_cell[cell['global_id']]
            label = min(places, key=lambda p: (-p['source_population_for_label_rank'],p['geoname_id'])) if places else None
            result.append(dict(global_id=cell['global_id'], population_2020=count,
                population_valid_fraction=min(1.,valid_area/area), country_population_2020=parts,
                settlement_ids=[p['geoname_id'] for p in places], label_settlement_id=label['geoname_id'] if label else None))
        independent, valid_area, area = allocate(source, domain)
    total = math.fsum(counts.values())
    if abs(total-independent) > max(1e-5,total*1e-9):
        raise ValueError('Independent population footprint conservation failed')
    rounded = rounded_counts(counts)
    for cell in result:
        cell['population_rounded'] = rounded[cell['global_id']]
    if config['historical_targets']:
        raise ValueError('No reviewed matching historical territory supplied; use the explicit target/denominator API')
    data = dict(schema_version=1, population_epoch=2020, historical_population=None, cells=result, settlements=settlements)
    diagnostics = dict(seconds=time.perf_counter()-started, allocation_method=METHOD,
        source_units='inhabitants per source cell', source_nodata=-200, modern_population=total,
        independent_footprint_population=independent, absolute_conservation_error=abs(total-independent),
        rounded_population=sum(rounded.values()), population_valid_fraction=valid_area/area,
        country_population={iso:math.fsum(c['country_population_2020'].get(iso,0) for c in result)
                            for iso in sorted({k for c in result for k in c['country_population_2020']})},
        settlements=len(settlements), cells_with_settlements=sum(bool(c['settlement_ids']) for c in result),
        historical_population='unavailable: no reviewed target table',
        references=['https://human-settlement.emergency.copernicus.eu/ghs_pop2023.php',
                    'settlements/geonames-readme.txt'],
        assumptions=['Uniform counts within each source pixel','Natural Earth modern borders, not historical territory',
                     'Country mask gaps retain UNASSIGNED population; GeoNames counts only rank labels'])
    return data, diagnostics
