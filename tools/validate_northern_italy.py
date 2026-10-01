"""Read-only ECHMAP01/02 audit against supplied CSV/GeoJSON; never rebuilds GIS.

The ECHMAP02 contract was checked against map_v2/binary.py, grid.py,
build.py and terrain.py. Only Python's standard library is required.
"""
import argparse
import collections
import csv
import hashlib
import json
import math
import struct
from pathlib import Path


def audit_v1(p):
    binary = (p / 'northern_italy.echmap').read_bytes()
    h = struct.unpack_from('<8s9I9d', binary)
    assert h[:4] == (b'ECHMAP01', 1, 116, 32)
    assert len(binary) == 116 + h[6] * 32
    fields = 'global_id macro_id elev_mean_m elev_min_m elev_max_m relief_m built_q cropland_q forest_q grass_shrub_q wetland_q water_q bare_q snow_q road_class rail_class river_class flags'.split()
    cells = [dict(zip(fields, struct.unpack_from('<IIhhhH11BH3x', binary, 116+i*32))) for i in range(h[6])]
    by_id = {c['global_id']: c for c in cells}
    assert len(by_id) == len(cells)
    metadata = json.loads((p/'northern_italy_metadata.json').read_text(encoding='utf-8'))
    assert metadata['region']['active_micro_hexes'] == len(cells)
    with (p/'northern_italy_microhexes.csv').open(encoding='utf-8', newline='') as file:
        rows = list(csv.DictReader(file))
    assert len(rows) == len(cells) and len({int(r['global_id']) for r in rows}) == len(cells)
    for row in rows:
        assert all(int(float(row[f])) == by_id[int(row['global_id'])][f] for f in fields)
        assert divmod(int(row['global_id']), h[4]) == (int(row['row']), int(row['col']))
    side, radius, scale = h[14], h[18], math.cos(math.radians(h[15]))
    xmin = -math.pi * radius * scale
    ymin = radius * scale * math.log(math.tan(math.pi/4+math.radians(h[16])/2))
    def projected(lon, lat):
        return radius*scale*math.radians(lon), radius*scale*math.log(math.tan(math.pi/4+math.radians(lat)/2))
    def geometry(name, identity, cols, factor):
        features = json.loads((p/name).read_text(encoding='utf-8'))['features']
        result = {}
        for feature in features:
            props=feature['properties']; id=props[identity]; assert id not in result
            row,col=divmod(id,cols); cx=xmin+(col+(row%2)/2)*math.sqrt(3)*side*factor;cy=ymin+row*1.5*side*factor
            assert abs(cx-props['center_x_m']) < .02 and abs(cy-props['center_y_m']) < .02
            ring=feature['geometry']['coordinates'][0];assert len(ring)==7 and ring[0]==ring[-1]
            points=[projected(*point) for point in ring[:6]]
            for i,(x,y) in enumerate(points):
                a=math.radians(30+60*i);assert abs(x-cx-side*factor*math.cos(a))<.02 and abs(y-cy-side*factor*math.sin(a))<.02
            result[id]=(props,points)
        return result
    micro=geometry('northern_italy_microhexes.geojson','global_id',h[4],1)
    macro=geometry('northern_italy_macrohexes.geojson','macro_id',h[8],h[7])
    assert set(micro)==set(by_id)
    assert set(macro)=={c['macro_id'] for c in cells}
    for id,(props,_) in micro.items():
        assert all(props[f]==by_id[id][f] for f in fields)
        poly=macro[props['macro_id']][1];x,y=props['center_x_m'],props['center_y_m']
        for (ax,ay),(bx,by) in zip(poly,poly[1:]+poly[:1]):
            assert (bx-ax)*(y-ay)-(by-ay)*(x-ax) >= -1
    counts=collections.Counter(c['macro_id'] for c in cells)
    return {'format': 'ECHMAP01', 'micro_count':len(cells),'macro_count':len(macro),'children_histogram':dict(sorted(collections.Counter(counts.values()).items())),'binary_sha256':hashlib.sha256(binary).hexdigest(),'csv_and_geojson':'all identities, raw attributes, centres, six vertices and parent containment match'}

CHANNELS = ('built', 'cropland', 'forest', 'grass_shrub', 'wetland', 'water', 'bare', 'snow')
GRID_FIELDS = ('earth_radius_m', 'true_scale_latitude_deg', 'minimum_latitude_deg',
               'maximum_latitude_deg', 'projected_micro_side_m', 'origin_x_m',
               'origin_y_m', 'centre_latitude_deg', 'centre_longitude_deg', 'width_m', 'height_m')
CELL_FIELDS = ('global_id', 'local_index', 'row', 'col', 'macro_index', 'center_x_m',
               'center_y_m', 'longitude', 'latitude', 'elev_mean_m', 'elev_min_m',
               'elev_max_m', 'relief_m') + tuple(c + '_fraction' for c in CHANNELS) + tuple(
                   c + '_q' for c in CHANNELS) + ('road_class', 'rail_class', 'river_class',
                   'landform_id', 'natural_cover_id', 'urban_id', 'special_surface_id', 'terrain_id',
                   'settlement_boundary_uncertain')
COMPONENT_FIELDS = ('landform_id', 'natural_cover_id', 'urban_id', 'special_surface_id',
                    'terrain_id', 'settlement_boundary_uncertain')
DIRECTIONS = ((1, 0), (1, -1), (0, -1), (-1, 0), (-1, 1), (0, 1))
VERTICES = ((1, 1), (0, 2), (-1, 1), (-1, -1), (0, -2), (1, -1))
RUNTIME_FILES = ('northern_italy.echmap', 'northern_italy_metadata.json',
                 'northern_italy_macrohexes.geojson', 'macro_membership.json',
                 'terrain_catalogue.json', 'terrain_rules_used.json')


def require(condition, message):
    if not condition:
        raise ValueError(message)


def document(p, name):
    return json.loads((p / name).read_text(encoding='utf-8'))


def validate_terrain_policy(meta, rules):
    """Independent version/unit checks; no GIS package or runtime imports."""
    candidate = meta.get('candidate')
    v3 = False
    if candidate is not None:
        require(isinstance(candidate, dict) and type(candidate.get('schema_version')) is int
                and candidate['schema_version'] == 1, 'unsupported candidate schema')
        if 'scenario_version' in candidate:
            require(type(candidate['scenario_version']) is int and candidate['scenario_version'] == 3,
                    'unsupported candidate scenario version')
            v3 = True
    expected = dict(version=1, mountains=dict(mean_elevation_m=1200.0, relief_m=500.0),
        hills=dict(mean_elevation_m=450.0, relief_m=180.0),
        natural_cover=dict(forest_nonwater=.3, wetland_nonwater=.2, bare_nonwater=.5),
        urban=dict(town_nonwater=.1, city_nonwater=.35, city_min_component=2),
        special=dict(water_total=.6, snow_nonwater=.5))
    if v3:
        policy = rules.get('urban')
        require(isinstance(policy, dict) and set(policy) == {'policy_version','metric','denominator',
                'town_threshold','city_threshold','city_min_component','missing_coverage'},
                'unsupported V3 urban policy fields')
        require(type(policy['policy_version']) is int and policy['policy_version'] == 1
                and policy['metric'] == 'combined-built-proxy-v1'
                and policy['denominator'] in ('whole_hex','nonwater')
                and policy['missing_coverage'] == 'reject', 'unsupported V3 urban units or missingness')
        require(all(type(policy[k]) in (int,float) and math.isfinite(policy[k])
                    for k in ('town_threshold','city_threshold'))
                and 0 <= policy['town_threshold'] < policy['city_threshold'] <= 1,
                'invalid V3 urban thresholds')
        require(type(policy['city_min_component']) is int and 1 <= policy['city_min_component'] <= 217,
                'invalid V3 urban component bound')
        policy_bytes = json.dumps(policy, sort_keys=True, ensure_ascii=False, separators=(',',':'), allow_nan=False).encode('utf-8')
        require(candidate.get('urban_policy') == policy
                and candidate.get('urban_policy_sha256') == hashlib.sha256(policy_bytes).hexdigest(),
                'V3 effective urban policy identity mismatch')
        expected.update(version=2, urban=policy)
    require(json.dumps(rules, sort_keys=True, allow_nan=False) == json.dumps(expected, sort_keys=True),
            'unsupported terrain rules outside effective urban policy')
    return v3


def validate_urban_observations(value, cells):
    """Check coverage and the exact metric denominator against stored binary cover."""
    require(value.get('schema_version') == 1 and type(value['schema_version']) is int,
            'unsupported urban observations schema')
    observed = value.get('cells')
    require(isinstance(observed, list) and [c.get('global_id') for c in observed]
            == [c['global_id'] for c in cells], 'urban observation footprint/order differs')
    names = {'global_id','combined_whole_hex_fraction','combined_nonwater_fraction',
             'esa_urban_whole_hex_fraction','ghs_built_whole_hex_fraction','landcover_valid_fraction',
             'built_valid_fraction','unknown_landcover_fraction','water_fraction'}
    for observation, cell in zip(observed, cells):
        require(set(observation) == names, 'unsupported urban observation fields')
        for name in names - {'global_id','combined_nonwater_fraction'}:
            value = observation[name]
            require(type(value) in (int,float) and math.isfinite(value) and 0 <= value <= 1+2e-6,
                    'invalid urban observation fraction')
        require(observation['landcover_valid_fraction'] >= 1-2e-6
                and observation['built_valid_fraction'] >= 1-2e-6
                and observation['unknown_landcover_fraction'] <= 2e-6,
                'V3 urban policy rejects missing or unknown source coverage')
        require(abs(observation['combined_whole_hex_fraction']-cell['built_fraction']) <= 2e-6
                and abs(observation['water_fraction']-cell['water_fraction']) <= 2e-6,
                'urban observations disagree with binary measurements')
        nonwater = 1-cell['water_fraction']
        value = observation['combined_nonwater_fraction']
        if nonwater <= 1e-12:
            require(value is None, 'missing nonwater denominator must be null')
        else:
            require(type(value) in (int,float) and math.isfinite(value) and 0 <= value <= 1+2e-6
                    and abs(value-cell['built_fraction']/nonwater) <= 2e-6,
                    'urban nonwater fraction differs')


def edge(a, b):
    return tuple(sorted((a, b)))


def cell_vertices(c):
    u, v = 2*c['col'] + (c['row'] & 1), 3*c['row']
    return [(u+du, v+dv) for du, dv in VERTICES]


def edges(vertices):
    return [edge(a, b) for a, b in zip(vertices, vertices[1:] + vertices[:1])]


def axial(c):
    return c['col'] - c['row']//2, c['row']


def audit_v2(p):
    raw = (p/'northern_italy.echmap').read_bytes()
    header, cell_record, macro_record = (struct.Struct(f) for f in ('<8s10I11d64s64s', '<5I16d16BI', '<I4i2IB3x'))
    require(len(raw) >= header.size, 'truncated ECHMAP02 header')
    h = header.unpack_from(raw)
    require(h[:5] == (b'ECHMAP02', 2, 264, 168, 32), 'unsupported V2 header/record sizes')
    cols, rows, nc, nm, ni, flags = h[5:11]
    require(nc and nm and ni == nc and flags == 0, 'invalid counts/readiness flags')
    require(len(raw) == header.size + nc*cell_record.size + nm*macro_record.size + ni*4, 'truncated/trailing binary tables')
    require((cols, rows) == (4952, 2814), 'unsupported global grid dimensions')
    grid = dict(zip(GRID_FIELDS, h[11:22]))
    require(all(math.isfinite(v) for v in grid.values()), 'non-finite grid field')
    require(grid['width_m'] > 0 and grid['height_m'] > 0 and -85 < grid['centre_latitude_deg'] < 85 and
            -180 <= grid['centre_longitude_deg'] <= 180, 'invalid region centre/dimensions')
    for name, value, expected in zip(('grid_id', 'hierarchy_id'), h[22:24],
                                    ('echelon-spherical-mercator-odd-r-v1', 'axial-r8-a9_8-b-8_17-v1')):
        require(value == expected.encode('ascii').ljust(64, b'\0'), 'invalid '+name)
        grid[name] = expected
    grid.update(columns=cols, rows=rows)
    meta = document(p, 'northern_italy_metadata.json')
    require(meta['format'] == 'ECHMAP02' and meta['version'] == 2, 'metadata format mismatch')
    require((meta['active_micro_count'], meta['macro_count']) == (nc, nm), 'metadata count mismatch')
    require(all(meta[name] is False for name in ('global_seam_ready', 'connected_networks_ready', 'river_movement_ready')), 'unsupported metadata readiness')
    require(all(meta['grid'][k] == v for k, v in grid.items()), 'metadata grid differs from binary')
    require((grid['earth_radius_m'], grid['true_scale_latitude_deg'], grid['minimum_latitude_deg'], grid['maximum_latitude_deg']) ==
            (6371008.8, 50., -58., 72.), 'fixed-grid projection mismatch')
    radius = grid['earth_radius_m'] * math.cos(math.radians(grid['true_scale_latitude_deg']))
    side = grid['projected_micro_side_m']
    require(abs(side - 2*math.pi*radius/(cols*math.sqrt(3))) < 1e-9, 'hex side differs from fixed grid')
    require(abs(grid['origin_x_m'] + math.pi*radius) < 1e-7 and
            abs(grid['origin_y_m'] - radius*math.log(math.tan(math.pi/4+math.radians(-58)/2))) < 1e-7, 'grid origins differ')

    cells = [dict(zip(CELL_FIELDS, cell_record.unpack_from(raw, header.size+i*cell_record.size))) for i in range(nc)]
    ids = [c['global_id'] for c in cells]
    require(ids == sorted(set(ids)) and ids[-1] < cols*rows, 'duplicate/unsorted/out-of-bounds global IDs')
    by_id, by_axial = {c['global_id']: c for c in cells}, {axial(c): c for c in cells}
    for index, c in enumerate(cells):
        require(c['local_index'] == index and divmod(c['global_id'], cols) == (c['row'], c['col']), 'cell local/global coordinates differ')
        require(all(math.isfinite(v) for v in c.values()), 'non-finite cell attribute')
        require(c['elev_min_m'] <= c['elev_mean_m'] <= c['elev_max_m'] and
                abs(c['relief_m'] - c['elev_max_m'] + c['elev_min_m']) < 1e-7, 'invalid elevation/relief')
        fractions = [c[ch+'_fraction'] for ch in CHANNELS]
        require(all(0 <= v <= 1 for v in fractions) and abs(math.fsum(fractions)-1) < 1e-8, 'invalid cover fractions')
        scaled = [255*v/math.fsum(fractions) for v in fractions]
        quantized = [math.floor(v) for v in scaled]
        for i in sorted(range(8), key=lambda j: (-(scaled[j]-quantized[j]), j))[:255-sum(quantized)]:
            quantized[i] += 1
        require(quantized == [c[ch+'_q'] for ch in CHANNELS], 'noncanonical quantized cover')
        require(c['road_class'] <= 4 and c['rail_class'] <= 2 and c['river_class'] <= 3, 'invalid infrastructure summary')
        require(c['settlement_boundary_uncertain'] in (0, 1), 'unknown uncertainty flag')
        c['settlement_boundary_uncertain'] = bool(c['settlement_boundary_uncertain'])
        x = grid['origin_x_m'] + math.sqrt(3)*side*(c['col']+.5*(c['row'] & 1))
        y = grid['origin_y_m'] + 1.5*side*c['row']
        require(abs(c['center_x_m']-x) < 1e-6 and abs(c['center_y_m']-y) < 1e-6, 'projected cell centre differs')
        require(abs(c['longitude']-math.degrees(x/radius)) < 1e-9 and
                abs(c['latitude']-math.degrees(2*math.atan(math.exp(y/radius))-math.pi/2)) < 1e-9, 'geographic cell centre differs')
        # The writer selected centres in a local spherical azimuthal-equidistant
        # square. Validate that crop directly without pyproj or GIS regeneration.
        lat0, lat = math.radians(grid['centre_latitude_deg']), math.radians(c['latitude'])
        dl = math.radians(c['longitude']-grid['centre_longitude_deg'])
        angle = math.acos(max(-1, min(1, math.sin(lat0)*math.sin(lat)+math.cos(lat0)*math.cos(lat)*math.cos(dl))))
        scale = angle/math.sin(angle) if abs(angle) >= 1e-12 else 1
        crop_x = grid['earth_radius_m']*scale*math.cos(lat)*math.sin(dl)
        crop_y = grid['earth_radius_m']*scale*(math.cos(lat0)*math.sin(lat)-math.sin(lat0)*math.cos(lat)*math.cos(dl))
        require(abs(crop_x) <= grid['width_m']/2+.02 and abs(crop_y) <= grid['height_m']/2+.02,
                'cell centre is outside the metadata regional crop')

    membership = document(p, 'macro_membership.json')
    require(all(membership[k] == v for k, v in {'hierarchy_id': grid['hierarchy_id'], 'axial_origin': [0, 0],
            'basis_a': [9, 8], 'basis_b': [-8, 17], 'radius': 8, 'complete_size': 217, 'global_seam_ready': False}.items()), 'membership hierarchy mismatch')
    require(len(membership['macros']) == nm, 'membership macro count mismatch')
    macros, offset, assigned = [], 0, set()
    macro_start = header.size + nc*cell_record.size
    member_start = macro_start + nm*macro_record.size
    for i in range(nm):
        pos = macro_start+i*macro_record.size
        values = macro_record.unpack_from(raw, pos)
        mi, a, b, q, r, start, count, complete = values
        require(mi == i and (q, r) == (9*a-8*b, 8*a+17*b), 'invalid macro index/lattice')
        require(raw[pos+29:pos+32] == b'\0\0\0' and complete <= 1, 'reserved macro flags')
        require(start == offset and 0 < count <= min(217, ni-offset), 'invalid macro membership range')
        members = list(struct.unpack_from('<'+str(count)+'I', raw, member_start+start*4))
        offset += count
        require(members == sorted(set(members)) and max(members) < nc and not assigned.intersection(members), 'invalid/repeated member index')
        require(bool(complete) == (count == 217), 'incorrect complete parent flag')
        assigned.update(members)
        m = dict(zip(('macro_index', 'lattice_a', 'lattice_b', 'center_q', 'center_r'), values[:5]), members=members, complete=bool(complete))
        require(membership['macros'][i] == dict(m, member_global_ids=[cells[j]['global_id'] for j in members]), 'JSON membership differs from binary')
        for j in members:
            cq, cr = axial(cells[j]); dq, dr = cq-q, cr-r
            require(cells[j]['macro_index'] == i and max(abs(dq), abs(dr), abs(dq+dr)) <= 8, 'wrong parent/radius')
        macros.append(m)
    require(offset == ni and len(assigned) == nc and len({(m['lattice_a'],m['lattice_b']) for m in macros}) == nm, 'incomplete/repeated parents')

    with (p/'northern_italy_microhexes.csv').open(encoding='utf-8-sig', newline='') as file:
        csv_rows = list(csv.DictReader(file))
    require(len(csv_rows) == nc and {int(c['global_id']) for c in csv_rows} == set(ids), 'CSV identities differ')
    csv_by_id = {int(c['global_id']): c for c in csv_rows}
    for c in cells:
        source = csv_by_id[c['global_id']]
        for field, expected in c.items():
            actual = source[field] == 'True' if isinstance(expected, bool) else float(source[field])
            require(actual == expected, 'CSV/binary attribute differs: '+field)
        q, r = axial(c)
        require((int(source['q']), int(source['r'])) == (q, r), 'CSV axial coordinate differs')
        m = macros[c['macro_index']]
        require((int(source['macro_a']), int(source['macro_b'])) == (m['lattice_a'], m['lattice_b']), 'CSV macro lattice differs')

    def geometry_edges(geometry):
        require(geometry['type'] in ('Polygon', 'MultiPolygon'), 'unsupported polygon geometry')
        polygons = [geometry['coordinates']] if geometry['type'] == 'Polygon' else geometry['coordinates']
        result = collections.Counter()
        for polygon in polygons:
            for ring in polygon:
                require(len(ring) >= 4 and ring[0] == ring[-1], 'unclosed/empty polygon ring')
                vertices = []
                for lon, lat in ring[:-1]:
                    x, y = radius*math.radians(lon), radius*math.log(math.tan(math.pi/4+math.radians(lat)/2))
                    u, v = (x-grid['origin_x_m'])/(math.sqrt(3)*side/2), (y-grid['origin_y_m'])/(side/2)
                    require(abs(u-round(u)) < 1e-7 and abs(v-round(v)) < 1e-7, 'geometry vertex off exact hex lattice')
                    vertices.append((round(u), round(v)))
                result.update(edges(vertices))
        require(all(v == 1 for v in result.values()), 'duplicate polygon edges')
        return set(result)

    micro_features = document(p, 'northern_italy_microhexes.geojson')['features']
    require(len(micro_features) == nc and {f['id'] for f in micro_features} == set(ids), 'micro geometry identities differ')
    for f in micro_features:
        c, props = by_id[f['id']], f['properties']
        require(all(props[k] == v for k, v in c.items()), 'micro geometry binary attributes differ')
        require(set(props) == set(csv_by_id[f['id']]), 'CSV/GeoJSON attribute fields differ')
        require(all((csv_by_id[f['id']][k] == 'True' if isinstance(v, bool) else float(csv_by_id[f['id']][k])) == v
                    for k, v in props.items()), 'CSV/GeoJSON extra attributes differ')
        require(geometry_edges(f['geometry']) == set(edges(cell_vertices(c))), 'micro polygon vertices differ')
    macro_features = document(p, 'northern_italy_macrohexes.geojson')['features']
    require(len(macro_features) == nm and {f['id'] for f in macro_features} == set(range(nm)), 'macro geometry identities differ')
    for f in macro_features:
        m = macros[f['id']]
        require(f['properties'] == m, 'macro geometry properties differ')
        counts = collections.Counter(e for j in m['members'] for e in edges(cell_vertices(cells[j])))
        require(all(v <= 2 for v in counts.values()), 'invalid cell-edge multiplicity')
        require(geometry_edges(f['geometry']) == {e for e, n in counts.items() if n == 1}, 'macro geometry does not equal explicit member boundary')

    catalogue = document(p, 'terrain_catalogue.json')
    rules = document(p, 'terrain_rules_used.json')
    require(meta['terrain_catalogue'] == 'terrain_catalogue.json' and meta['rules'] == 'terrain_rules_used.json', 'metadata catalogue/rules paths differ')
    v3 = validate_terrain_policy(meta, rules)
    require(catalogue['catalogue_id'] == 'echelon-hybrid-terrain-v2' and catalogue['version'] == 1
            and rules['version'] == (2 if v3 else 1), 'unsupported catalogue/rules')
    if v3:
        validate_urban_observations(document(p, 'urban-observations.json'), cells)
    require(set(catalogue['terrain_ids']) == {str(i) for i in range(20)}, 'incomplete terrain catalogue')
    expected_components, dense = {}, set()
    for c in cells:
        gid = c['global_id']
        lf = next((level for level, group in ((2, 'mountains'), (1, 'hills')) if
                   c['relief_m'] >= rules[group]['relief_m'] or c['elev_mean_m'] >= rules[group]['mean_elevation_m']), 0)
        water = c['water_fraction']; nonwater = 1-water
        relative = {ch: c[ch+'_fraction']/nonwater if nonwater > 1e-12 else 0 for ch in CHANNELS if ch != 'water'}
        natural = next((value for value, ch in ((2, 'wetland'), (1, 'forest'), (3, 'bare')) if relative[ch] >= rules['natural_cover'][ch+'_nonwater']), 0)
        special = 1 if water >= rules['special']['water_total'] else 2 if relative['snow'] >= rules['special']['snow_nonwater'] else 0
        policy = rules['urban']
        fraction = c['built_fraction'] if v3 and policy['denominator'] == 'whole_hex' else relative['built']
        urban = int(fraction >= (policy['town_threshold'] if v3 else policy['town_nonwater'])
                    and (not v3 or special == 0))
        if special == 0 and fraction >= (policy['city_threshold'] if v3 else policy['city_nonwater']):
            dense.add(gid)
        expected_components[gid] = dict(landform_id=lf, natural_cover_id=natural, urban_id=urban,
                                        special_surface_id=special, settlement_boundary_uncertain=False)
    def neighbors(c):
        q,r = axial(c)
        return [by_axial.get((q+dq,r+dr)) for dq,dr in DIRECTIONS]
    remaining = set(dense)
    while remaining:
        seed = min(remaining); remaining.remove(seed)
        component, todo, cropped = [seed], collections.deque([seed]), False
        while todo:
            for neighbor in neighbors(by_id[todo.popleft()]):
                if neighbor is None:
                    cropped = True
                elif neighbor['global_id'] in remaining:
                    gid = neighbor['global_id']; remaining.remove(gid); component.append(gid); todo.append(gid)
        for gid in component:
            expected_components[gid]['settlement_boundary_uncertain'] = cropped
            if len(component) >= rules['urban']['city_min_component']:
                expected_components[gid]['urban_id'] = 2
    adjacency, crop_edges = 0, 0
    for c in cells:
        x = expected_components[c['global_id']]
        if x['urban_id'] and any(n is None for n in neighbors(c)):
            x['settlement_boundary_uncertain'] = True
        x['terrain_id'] = 17+x['special_surface_id'] if x['special_surface_id'] else (9+3*x['urban_id']+x['landform_id']) if x['urban_id'] else 3*x['natural_cover_id']+x['landform_id']
        require(all(c[k] == v for k,v in x.items()), 'stored hybrid classification differs from documented rules')
        for n in neighbors(c):
            if n is None:
                crop_edges += 1
            else:
                adjacency += 1
                require(c in neighbors(n), 'nonreciprocal adjacency')
                require(len(set(edges(cell_vertices(c))) & set(edges(cell_vertices(n)))) == 1, 'neighbor polygons do not share one edge')
    verified_hashes = {}
    complete = document(p, 'build_complete.json')
    require(complete['format'] == 'ECHMAP02' and complete['owner'] == 'northern-italy-map-v2', 'invalid build marker')
    for name, expected in complete['checksums_sha256'].items():
        require(Path(name).name == name, 'build marker contains nonlocal path')
        actual = hashlib.sha256((p/name).read_bytes()).hexdigest()
        require(actual == expected, 'source build checksum differs: '+name)
        verified_hashes[name] = actual
    return {'format': 'ECHMAP02', 'micro_count': nc, 'macro_count': nm,
            'complete_macros': sum(m['complete'] for m in macros),
            'children_histogram': dict(sorted(collections.Counter(len(m['members']) for m in macros).items())),
            'reciprocal_neighbor_pairs': adjacency//2, 'crop_edges': crop_edges,
            'terrain_labels': dict(sorted(collections.Counter(catalogue['terrain_ids'][str(c['terrain_id'])] for c in cells).items())),
            'source_altitude_only_mountains': sum(c['landform_id'] == 2 and c['relief_m'] < rules['mountains']['relief_m'] for c in cells),
            'binary_sha256': hashlib.sha256(raw).hexdigest(), 'verified_build_checksums': len(verified_hashes),
            'csv_and_geojson': 'all attributes, exact micro vertices, member-derived macro boundaries and membership match',
            'hybrid_classification': 'all stored components, quantized channels and settlement uncertainty match supplied rules'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source', type=Path, nargs='?', default=Path('imports/northern_italy'))
    parser.add_argument('--runtime', type=Path, help='also verify packaged V2 runtime assets are byte-for-byte source copies')
    args = parser.parse_args()
    magic = (args.source/'northern_italy.echmap').read_bytes()[:8]
    require(magic in (b'ECHMAP01', b'ECHMAP02'), 'unknown ECHMAP magic')
    report = audit_v2(args.source) if magic == b'ECHMAP02' else audit_v1(args.source)
    if args.runtime:
        require(magic == b'ECHMAP02', '--runtime comparison is for the V2 package')
        for name in RUNTIME_FILES:
            require((args.source/name).read_bytes() == (args.runtime/name).read_bytes(), 'runtime copy differs: '+name)
        report['runtime_byte_identical_files'] = len(RUNTIME_FILES)
    print(json.dumps(report, indent=2))


if __name__ == '__main__':
    main()
