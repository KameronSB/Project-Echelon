"""Bounded offline orchestration, content identities and atomic publication."""
from __future__ import annotations

import argparse
import collections
import csv
import hashlib
import html
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
RAW = ROOT/'map-generation/data/raw'
WORK = ROOT/'map-generation/data/candidate-work'
OUTPUT = ROOT/'map-generation/output/northern-italy-candidate'
CONFIG = ROOT/'map-generation/northern-italy/candidate.json'
V3_CONFIG = ROOT/'map-generation/northern-italy/v3.json'
V3_OUTPUT = ROOT/'map-generation/output/northern-italy-v3'
VERSION = '0.2.0'


def canonical(value):
    # JSON object keys are strings. Normalise before sorting so an in-memory
    # numeric-key dictionary hashes identically after checkpoint round-tripping.
    normalised=json.loads(json.dumps(value,ensure_ascii=False,allow_nan=False))
    return json.dumps(normalised, sort_keys=True, ensure_ascii=False, separators=(',', ':'), allow_nan=False).encode('utf-8')


def digest(data):
    return hashlib.sha256(data).hexdigest()


def inside(path, root=ROOT):
    resolved = Path(path).resolve()
    if not resolved.is_relative_to(root.resolve()):
        raise ValueError(f'Path escapes allowed checkout directory: {path}')
    return resolved


def output_path(path):
    resolved = inside(path, ROOT/'map-generation/output')
    if resolved == (ROOT/'map-generation/output').resolve() or resolved.is_relative_to(RAW.resolve()):
        raise ValueError('Output overlaps protected data')
    return resolved


def tree_bytes(root):
    if not root.exists():
        return 0
    total = 0
    for path in root.rglob('*'):
        resolved = inside(path)
        if resolved.is_relative_to(RAW.resolve()):
            raise ValueError('Candidate workspace aliases raw data')
        if path.is_file():
            total += path.stat().st_size
    return total


class Budget:
    def __init__(self, config):
        self.limit = config['workspace_budget_bytes']
        self.floor = config['minimum_free_bytes']
        if self.limit > 2_000_000_000 or self.floor < 22_000_000_000:
            raise ValueError('Requested storage limits weaken the authorised cap/floor')
        self.peak = 0
        self.minimum_free = shutil.disk_usage(ROOT).free

    def check(self, additional=0):
        inside(WORK)
        output_path(OUTPUT)
        used = tree_bytes(WORK)+tree_bytes(ROOT/'map-generation/output')
        free = shutil.disk_usage(ROOT).free
        self.peak = max(self.peak, used)
        self.minimum_free = min(self.minimum_free, free)
        if used+additional > self.limit or free-additional < self.floor:
            raise ValueError(f'Candidate storage limit: used={used}, requested={additional}, free={free}, cap={self.limit}, floor={self.floor}')
        return dict(workspace_bytes=used, free_bytes=free)

    def write(self, path, content):
        inside(path)
        if path.resolve().is_relative_to(RAW.resolve()):
            raise ValueError('Refusing write to raw data')
        self.check(len(content))
        path.parent.mkdir(parents=True, exist_ok=True)
        # Exclusive creation prevents a pre-existing symlink/hardlink scratch
        # filename from turning an otherwise safe write into a raw-file edit.
        with tempfile.NamedTemporaryFile(prefix=path.name+'.',suffix='.partial',dir=path.parent,delete=False) as stream:
            temporary = Path(stream.name)
            stream.write(content)
        self.check()
        temporary.replace(path)
        self.check()


def source_state():
    inside(RAW)
    manifest = json.loads((RAW/'manifest.json').read_text(encoding='utf-8'))
    files = {}
    for key, entry in sorted(manifest['assets'].items()):
        path = inside(RAW/entry['asset']['relative_path'], RAW)
        stat = path.stat()
        if stat.st_size != entry['bytes']:
            raise ValueError('Source length changed: '+key)
        files[key] = dict(relative_path=entry['asset']['relative_path'],bytes=stat.st_size,
                          mtime_ns=stat.st_mtime_ns,sha256=entry['sha256'])
    metadata = {str(p.relative_to(RAW)):digest(p.read_bytes()) for p in
                (RAW/'manifest.json', RAW/'.echelon-store.json', RAW/'landcover-catalogue.json')}
    pointer = json.loads((ROOT/'map-generation/raw-data-location.local.json').read_text())
    if pointer['raw_root'] != 'map-generation/data/raw' or pointer['storage'] != 'repo':
        raise ValueError('Raw store location mismatch')
    if pointer['store_id'] != json.loads((RAW/'.echelon-store.json').read_text())['store_id']:
        raise ValueError('Raw store identity mismatch')
    return manifest, dict(files=files,metadata=metadata)


def verify_once(budget, state):
    receipt = WORK/'verified-sources.json'
    if receipt.exists() and json.loads(receipt.read_text()) == state:
        return 'reused matching full offline verification receipt'
    command = [sys.executable,str(ROOT/'map-generation/download_raw_data.py'),'verify']
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    budget.write(WORK/'verify.log', result.stdout.encode()+result.stderr.encode())
    if result.returncode:
        raise ValueError('Offline verification failed; see candidate-work/verify.log')
    budget.write(receipt,canonical(state))
    return '76-file offline verification completed; see candidate-work/verify.log'


def identity(config, state):
    import numpy, rasterio, fiona, shapely, pyproj
    source = {k:{x:v[x] for x in ('relative_path','bytes','sha256')} for k,v in state['files'].items()}
    code = {p.name:digest(p.read_bytes()) for p in sorted((ROOT/'map-generation/ech_mapgen').glob('*.py'))}
    assets = {p.name:digest(p.read_bytes()) for p in sorted((ROOT/config['grid_source']).iterdir()) if p.is_file()}
    versions=dict(python='.'.join(map(str,sys.version_info[:3])),numpy=numpy.__version__,rasterio=rasterio.__version__,
        fiona=fiona.__version__,shapely=shapely.__version__,pyproj=pyproj.__version__)
    return dict(schema_version=1,builder_version=VERSION,configuration=config,source_files=source,code=code,base_assets=assets,environment=versions)


def cache_stage(name, fingerprint, producer, resume, budget):
    path = WORK/'checkpoints'/f'{name}-{fingerprint}.json'
    if resume and path.exists():
        envelope = json.loads(path.read_text(encoding='utf-8'))
        if envelope['identity'] != fingerprint or digest(canonical(envelope['result'])) != envelope['result_sha256']:
            raise ValueError('Checkpoint identity/content mismatch')
        return envelope['result'], True
    result = producer()
    budget.write(path,canonical(dict(identity=fingerprint,result=result,result_sha256=digest(canonical(result)))))
    return result, False


def content_hash(directory, names):
    hashes = {name:digest((directory/name).read_bytes()) for name in sorted(names)}
    return digest(canonical(hashes)), hashes


def stage_fingerprint(provenance):
    """Source/config/grid/adapter identity, independent of export and previews.

    Exports are always rebuilt and validated. Editing a preview does not require
    repeating source aggregation when all processing inputs are unchanged.
    """
    inputs=dict(provenance)
    inputs['code']={name:value for name,value in provenance['code'].items() if name != 'candidate_build.py'}
    return digest(canonical(inputs))


def load_config(path, urban_policy=None):
    config=json.loads(inside(path).read_text(encoding='utf-8'))
    if config.get('scenario_version') == 3:
        from .candidate_terrain import validate_urban_policy
        policy_path=inside(urban_policy or ROOT/config['urban_policy_file'])
        policy=json.loads(policy_path.read_text(encoding='utf-8'))
        validate_urban_policy(policy)
        config['terrain_rules']['urban']=policy
        config['urban_policy_sha256']=digest(canonical(policy))
        config['urban_policy_file']=str(policy_path.relative_to(ROOT)).replace('\\','/')
    elif urban_policy is not None:
        raise ValueError('Urban policy override requires V3')
    return config


def urban_observations(cells):
    """Keep each metric and source coverage distinct; no missing-area filling."""
    rows=[]
    for cell in sorted(cells,key=lambda c:c['global_id']):
        source=cell['terrain_audit']
        land=1-cell['water_fraction']
        rows.append(dict(global_id=cell['global_id'],
            combined_whole_hex_fraction=cell['built_fraction'],
            combined_nonwater_fraction=cell['built_fraction']/land if land>1e-12 else None,
            esa_urban_whole_hex_fraction=source['source_channel_fractions']['built'],
            ghs_built_whole_hex_fraction=source['built_fraction'],
            landcover_valid_fraction=source['landcover_coverage'],
            built_valid_fraction=source['built_coverage'],
            unknown_landcover_fraction=source['unknown_class_fraction'],
            water_fraction=cell['water_fraction']))
    return dict(schema_version=1,cells=rows)


def lake_fingerprint(provenance):
    """Lake measurement identity deliberately excludes urban classification."""
    config=provenance['configuration']
    inputs=dict(observations=config['observation_content_hash'],
        geometry={key:config[key] for key in ('geometry_segment_max_m','terrain_area_crs','shoreline_segment_max_degrees')},
        lake_policy={key:value for key,value in config['places'].items() if key.startswith('lake_')},
        gshhg=provenance['source_files']['gshhg-2.3.7'],
        grid=provenance['base_assets'],adapter=provenance['code']['candidate_places.py'])
    return digest(canonical(inputs))


def write_export(stage, cells, grid, original, base, provenance, data, rivers, terrain_audit, budget, places=None):
    from .candidate_grid import audit, encode, projected_polygon, grid_crs
    from pyproj import Transformer
    membership = json.loads((base/'macro_membership.json').read_text())
    meta = json.loads((base/'northern_italy_metadata.json').read_text())
    # Retain only current required format metadata, not inherited V1 provenance/paths.
    keep = ('format','version','active_micro_count','macro_count','grid','global_seam_ready',
            'connected_networks_ready','river_movement_ready','terrain_catalogue','rules')
    meta = {k:meta[k] for k in keep}
    grid_extras=('coordinate_convention','macro_axial_origin','macro_basis_A','macro_basis_B','macro_radius')
    meta['grid']=dict(grid,**{k:meta['grid'][k] for k in grid_extras})
    meta['candidate'] = dict(schema_version=1,builder_version=VERSION,population_epoch=2020,historical_population=None,
        source_manifest='candidate-sources.json',population_and_settlements='candidate-data.json',
        canonical_rivers='candidate-rivers.json',terrain_audit='terrain-audit.json',
        infrastructure='road/rail unprocessed and unknown; legacy zero placeholder. Binary river_class retains legacy 3=river; sidecar class is separate discharge proxy.',
        macro_boundary='all loaded V2 children retained; no candidate omissions; partial parents are existing V2 crop clipping')
    payloads = {'northern_italy.echmap':encode(cells,original), 'northern_italy_metadata.json':canonical(meta),
        'candidate-data.json':canonical(data),'candidate-rivers.json':canonical(rivers['rivers']),
        'candidate-sources.json':canonical(provenance),'terrain-audit.json':canonical(terrain_audit),
        'diagnostic-geographic-rivers.geojson':canonical(rivers['geographic'])}
    for name in ('macro_membership.json','northern_italy_macrohexes.geojson','terrain_catalogue.json','terrain_rules_used.json'):
        payloads[name] = (base/name).read_bytes()
    if provenance['configuration'].get('scenario_version') == 3:
        if places is None:
            raise ValueError('V3 requires named places')
        policy=provenance['configuration']['terrain_rules']['urban']
        meta['candidate'].update(scenario_version=3, named_places='candidate-places.json',
            urban_policy=policy,urban_policy_sha256=digest(canonical(policy)),
            urban_policy_status='experimental-preview-not-promoted',urban_observations='urban-observations.json')
        payloads['northern_italy_metadata.json'] = canonical(meta)
        payloads['candidate-places.json'] = canonical(places)
        payloads['urban-observations.json'] = canonical(urban_observations(cells))
        payloads['terrain_rules_used.json'] = canonical(provenance['configuration']['terrain_rules'])
    for name, value in payloads.items():
        budget.write(stage/name,value)
    transform = Transformer.from_crs(grid_crs(grid),'EPSG:4326',always_xy=True)
    from shapely.geometry import mapping
    import shapely
    features, rows = [], []
    for cell in cells:
        m = membership['macros'][cell['macro_index']]
        props = {k:cell[k] for k in audit.CELL_FIELDS}
        props['settlement_boundary_uncertain'] = bool(props['settlement_boundary_uncertain'])
        props.update(q=audit.axial(cell)[0],r=audit.axial(cell)[1],macro_a=m['lattice_a'],macro_b=m['lattice_b'])
        rows.append(props)
        polygon = shapely.transform(projected_polygon(cell,grid),transform.transform,interleaved=False)
        features.append(dict(type='Feature',id=cell['global_id'],properties=props,geometry=mapping(polygon)))
    import io
    buffer = io.StringIO(newline='')
    writer = csv.DictWriter(buffer, fieldnames=list(rows[0])); writer.writeheader(); writer.writerows(rows)
    budget.write(stage/'northern_italy_microhexes.csv',buffer.getvalue().encode())
    budget.write(stage/'northern_italy_microhexes.geojson',canonical(dict(type='FeatureCollection',features=features)))
    names = list(payloads)+['northern_italy_microhexes.csv','northern_italy_microhexes.geojson']
    total_hash, hashes = content_hash(stage,names)
    budget.write(stage/'build_complete.json',canonical(dict(format='ECHMAP02',owner='northern-italy-map-v2',
        candidate_schema=1,checksums_sha256=hashes,canonical_content_hash=total_hash)))
    return total_hash, names


def preview(directory, budget):
    from .candidate_grid import read_grid, projected_polygon
    grid,cells,_ = read_grid(directory)
    data = json.loads((directory/'candidate-data.json').read_text(encoding='utf-8'))
    rivers = json.loads((directory/'candidate-rivers.json').read_text())
    geographic = json.loads((directory/'diagnostic-geographic-rivers.geojson').read_text())
    minx = min(c['center_x_m'] for c in cells)-4000; maxx = max(c['center_x_m'] for c in cells)+4000
    miny = min(c['center_y_m'] for c in cells)-4000; maxy = max(c['center_y_m'] for c in cells)+4000
    scale = 1050/(maxx-minx)
    def xy(x,y): return ((x-minx)*scale+25,(maxy-y)*scale+70)
    def points(coords): return ' '.join(f'{x:.2f},{y:.2f}' for x,y in (xy(*p) for p in coords))
    palette = ['#aaa36a','#8b855d','#787668','#42814b','#3d7149','#385d46','#699687','#52776e','#52665f',
        '#b2a78c','#968e7d','#807b72','#bd8567','#ab765d','#996b57','#ac5a50','#964c45','#85443e','#598da4','#e6eef0']
    pop = {c['global_id']:c for c in data['cells']}
    for mode,title in [('terrain','Hybrid terrain and loaded macro boundaries'),('population','2020 unscaled population and settlement labels'),('rivers','Canonical rivers and diagnostic source geometry')]:
        fragments = [f'<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="1250" viewBox="0 0 1100 1250"><rect width="1100" height="1250" fill="#f7f5ec"/><text x="25" y="28" font-family="sans-serif" font-size="21">Project Echelon — {title}</text><text x="25" y="51" font-family="sans-serif" font-size="12">2,230 V2 cells · 16 loaded parents · modern sources · population missing coverage retained</text>']
        byedge = collections.defaultdict(list)
        for c in cells:
            polygon = projected_polygon(c,grid)
            fill = palette[c['terrain_id']]
            if mode == 'population':
                import math
                t = min(1.,math.log1p(pop[c['global_id']]['population_2020'])/13)
                fill = f'rgb({int(250-170*t)},{int(246-120*t)},{int(225-50*t)})'
            if mode == 'rivers': fill='#e9e5d8'
            fragments.append(f'<polygon points="{points(list(polygon.exterior.coords))}" fill="{fill}" stroke="#ffffff" stroke-width=".15"><title>hex {c["global_id"]}; parent {c["macro_index"]}; population {pop[c["global_id"]]["population_2020"]:.3f}</title></polygon>')
            coords = list(polygon.exterior.coords)
            for a,b in zip(coords,coords[1:]):
                byedge[tuple(sorted((a,b)))].append(c['macro_index'])
        if mode=='terrain':
            for edge,parents in byedge.items():
                if len(parents)==1 or len(set(parents))>1:
                    fragments.append(f'<polyline points="{points(edge)}" fill="none" stroke="#182b23" stroke-width="1.15"/>')
            catalogue=json.loads((directory/'terrain_catalogue.json').read_text())['terrain_ids']
            fragments.append('<rect x="25" y="1100" width="1050" height="130" fill="#f7f5ec"/><text x="35" y="1117" font-family="sans-serif" font-size="12">Dark boundaries: stored V2 macro parents. Existing hybrid terrain catalogue:</text>')
            for index,terrain in enumerate(sorted({c['terrain_id'] for c in cells})):
                x=35+(index%4)*260; y=1135+(index//4)*22
                fragments.append(f'<rect x="{x}" y="{y-10}" width="14" height="14" fill="{palette[terrain]}"/><text x="{x+20}" y="{y+1}" font-family="sans-serif" font-size="11">{html.escape(catalogue[str(terrain)])}</text>')
        if mode=='rivers':
            from pyproj import Transformer
            from .candidate_grid import grid_crs
            transformer = Transformer.from_crs('EPSG:4326',grid_crs(grid),always_xy=True)
            for f in geographic.get('features',[]):
                geometry=f['geometry']; lines=[geometry['coordinates']] if geometry['type']=='LineString' else geometry['coordinates']
                for line in lines:
                    fragments.append(f'<polyline points="{points([transformer.transform(*p) for p in line])}" fill="none" stroke="#ce6f39" stroke-width=".7"/>')
            corners={c['corner_id']:c for c in rivers['corners']}
            for edge in rivers['edges']:
                coords=[(corners[c]['x_projected_m'],corners[c]['y_projected_m']) for c in edge['corner_ids']]
                fragments.append(f'<polyline points="{points(coords)}" fill="none" stroke="#1676a6" stroke-width="1.8"><title>{html.escape(edge["edge_id"])}</title></polyline>')
            by_id={c['global_id']:c for c in cells}
            for edge in rivers.get('unresolved_edges',[]):
                incidence=next(c for c in edge['cells'] if c['active'])
                vertices=list(projected_polygon(by_id[incidence['global_hex_id']],grid).exterior.coords)
                side=incidence['side']
                fragments.append(f'<polyline points="{points(vertices[side:side+2])}" fill="none" stroke="#a46400" stroke-width="1.6" stroke-dasharray="3 2"/>')
            fragments.append('<rect x="25" y="1125" width="1050" height="80" fill="#f7f5ec"/><text x="35" y="1145" font-family="sans-serif" font-size="13">Blue: canonical shared sides · Orange: geographic source (diagnostic only) · Dashed amber: unresolved optional sides</text><text x="35" y="1166" font-family="sans-serif" font-size="12">247 sides; Po 112 continuous sides; 66 unresolved sides. Minor rivers below selection threshold omitted.</text>')
        if mode=='population':
            selected={c['label_settlement_id'] for c in data['cells'] if c['label_settlement_id'] is not None}
            places=sorted((p for p in data['settlements'] if p['geoname_id'] in selected and p['feature_code'] != 'PPLX'),key=lambda p:(-p['source_population_for_label_rank'],p['geoname_id']))
            from pyproj import Transformer
            from .candidate_grid import grid_crs
            transformer=Transformer.from_crs('EPSG:4326',grid_crs(grid),always_xy=True)
            occupied=[]
            for p in places:
                x,y=xy(*transformer.transform(p['longitude'],p['latitude']))
                bounds=(x,y-16,x+8+len(p['name'])*6,y+4)
                if bounds[0]<25 or bounds[2]>1075 or any(not(bounds[2]<a or bounds[0]>c or bounds[3]<b or bounds[1]>d) for a,b,c,d in occupied):
                    continue
                occupied.append(bounds)
                fragments.append(f'<circle cx="{x:.2f}" cy="{y:.2f}" r="2" fill="#721f20"/><text x="{x+3:.2f}" y="{y-3:.2f}" font-family="sans-serif" font-size="10">{html.escape(p["name"])}</text>')
                if len(occupied)==28:
                    break
            fragments.append('<rect x="25" y="1125" width="1050" height="90" fill="#f7f5ec"/><text x="35" y="1144" font-family="sans-serif" font-size="12">Allocated 2020 residents per hex, logarithmic colour scale. Missing area remains unknown (2.73% overall).</text>')
            for index,count in enumerate((0,1000,10000,100000,400000)):
                t=min(1.,math.log1p(count)/13);x=35+index*200
                fill=f'rgb({int(250-170*t)},{int(246-120*t)},{int(225-50*t)})'
                fragments.append(f'<rect x="{x}" y="1160" width="25" height="16" fill="{fill}" stroke="#555"/><text x="{x+32}" y="1173" font-family="sans-serif" font-size="12">{count:,}</text>')
        fragments.append('</svg>')
        budget.write(directory/f'preview-{mode}.svg',''.join(fragments).encode())
    outputs=['preview-terrain.svg','preview-population.svg','preview-rivers.svg']
    if (directory/'candidate-places.json').exists():
        from .candidate_places import preview_places
        outputs.append(preview_places(directory,budget))
    return outputs


def validate(directory):
    from .candidate_grid import audit
    report = audit.audit_v2(directory)
    complete = json.loads((directory/'build_complete.json').read_text())
    actual,_=content_hash(directory,complete['checksums_sha256'])
    if actual != complete['canonical_content_hash']:
        raise ValueError('Canonical content hash mismatch')
    data=json.loads((directory/'candidate-data.json').read_text(encoding='utf-8'))
    if [c['global_id'] for c in data['cells']] != sorted({c['global_id'] for c in data['cells']}):
        raise ValueError('Unsorted/duplicate candidate population cells')
    report['canonical_content_hash']=actual
    meta=json.loads((directory/'northern_italy_metadata.json').read_text(encoding='utf-8'))
    if meta.get('candidate',{}).get('scenario_version') == 3:
        candidate=meta['candidate']
        rules=json.loads((directory/'terrain_rules_used.json').read_text(encoding='utf-8'))
        if candidate['urban_policy'] != rules['urban'] or candidate['urban_policy_sha256'] != digest(canonical(rules['urban'])):
            raise ValueError('Urban policy identity differs')
        for name in ('candidate-places.json','urban-observations.json'):
            if name not in complete['checksums_sha256']:
                raise ValueError('V3 mandatory sidecar missing from canonical manifest: '+name)
    return report


def reviewed_observations(config, provenance):
    """Reuse only the pinned complete candidate with matching raw/grid identities.

    V3 changes classification and names. It does not alter measured fractions,
    population allocation or fitted river topology, so these inputs are reused
    byte-for-byte from their independently validated first candidate.
    """
    source = output_path(ROOT/config['observation_source'])
    evidence = validate(source)
    if evidence['canonical_content_hash'] != config['observation_content_hash']:
        raise ValueError('Reviewed observation candidate content hash differs')
    previous = json.loads((source/'candidate-sources.json').read_text(encoding='utf-8'))
    for key in ('source_files', 'base_assets'):
        if previous[key] != provenance[key]:
            raise ValueError('Reviewed observation '+key+' identity differs')
    # Document the verified artifact, rather than pretending that raw stages ran.
    provenance['reused_observations'] = dict(canonical_content_hash=evidence['canonical_content_hash'],
        method='verified prior area allocations; V3 reclassification and named-place association',
        checksums_sha256=json.loads((source/'build_complete.json').read_text())['checksums_sha256'])
    return source


def build(args,config,budget,manifest,state):
    from .candidate_grid import read_grid
    from .candidate_terrain import build_terrain
    from .candidate_population import build_population
    from .candidate_rivers import build_rivers
    started=time.perf_counter()
    verification=verify_once(budget,state)
    provenance=identity(config,state)
    v3 = config.get('scenario_version') == 3
    observations = reviewed_observations(config,provenance) if v3 else None
    fingerprint=digest(canonical(provenance))
    stage=WORK/'staging'/fingerprint
    stage_key=stage_fingerprint(provenance)
    runtime=dict(config,_check_budget=budget.check)
    runtime.setdefault('terrain_rules',json.loads((ROOT/config['grid_source']/'terrain_rules_used.json').read_text()))
    base=inside(ROOT/config['grid_source']); grid,cells,original=read_grid(base)
    cache=WORK/'cache'; cache.mkdir(parents=True,exist_ok=True)
    places = place_report = None
    if v3:
        from .candidate_terrain import classify
        from .candidate_places import build_places, build_lakes
        print('V3: verified observation reuse; whole-cell urban classification and named places',flush=True)
        observed_grid,updated,_=read_grid(observations)
        if observed_grid != grid or [(c['global_id'],c['macro_index']) for c in updated] != [(c['global_id'],c['macro_index']) for c in cells]:
            raise ValueError('Observation grid or membership differs')
        audits=json.loads((observations/'terrain-audit.json').read_text(encoding='utf-8'))
        before={c['global_id']:c['urban_id'] for c in updated}
        for cell in updated:
            cell['terrain_audit']=audits[str(cell['global_id'])]
        classify(updated,runtime['terrain_rules'])
        previous_report=json.loads((observations/'validation.json').read_text(encoding='utf-8'))
        terrain_report=dict(observation_evidence=previous_report['terrain'],
            observation_timings_are_previous_build=True,
            previous_urban_counts=dict(collections.Counter(before.values())),
            urban_counts=dict(collections.Counter(c['urban_id'] for c in updated)),
            changed_urban_cell_ids=[c['global_id'] for c in updated if before[c['global_id']] != c['urban_id']])
        data=json.loads((observations/'candidate-data.json').read_text(encoding='utf-8'))
        pop_report=previous_report['population']
        rivers=dict(rivers=json.loads((observations/'candidate-rivers.json').read_text(encoding='utf-8')),
            geographic=json.loads((observations/'diagnostic-geographic-rivers.geojson').read_text(encoding='utf-8')),
            diagnostics=previous_report['rivers'])
        terrain_cached=population_cached=rivers_cached=True
        lake_result,lake_cached=cache_stage('v3-lakes',lake_fingerprint(provenance),
            lambda:build_lakes(updated,grid,RAW,manifest,runtime),True,budget)
        runtime['_cached_lake_result']=lake_result
        places,place_report=build_places(updated,grid,data,RAW,manifest,runtime)
        place_report['lake_measurements_cached']=lake_cached
    else:
        print('Terrain: area intersections and explicit mean/min/max variables',flush=True)
        terrain,terrain_cached=cache_stage('terrain',stage_key,lambda:build_terrain(cells,grid,RAW,manifest,runtime,cache),args.resume,budget)
        values,terrain_report=terrain
        updated=[values.get(c['global_id'],values.get(str(c['global_id']))) for c in cells]
        print('Population: independent footprint conservation and settlement assignment',flush=True)
        population,population_cached=cache_stage('population',stage_key,lambda:build_population(cells,grid,RAW,manifest,runtime,cache),args.resume,budget)
        data,pop_report=population
        print('Rivers: source topology and mandatory Po graph fit',flush=True)
        rivers,rivers_cached=cache_stage('rivers',stage_key,lambda:build_rivers(cells,grid,RAW,manifest,runtime,cache),args.resume,budget)
    river_classes=collections.defaultdict(int)
    for edge in rivers['rivers']['edges']:
        for incidence in edge['cells']:
            gid=incidence['global_hex_id']
            river_classes[gid]=3  # Existing binary enum: river (2 canal, 1 other waterway).
    for c in updated:
        c['river_class']=river_classes[c['global_id']]
    total_hash,names=write_export(stage,updated,grid,original,base,provenance,data,rivers,
        {str(c['global_id']):c['terrain_audit'] for c in updated},budget,places)
    audit=validate(stage)
    previews=preview(stage,budget)
    if v3:
        from .urban_comparison import build_comparison, inspect_built_metadata
        comparison,comparison_files=build_comparison(updated,grid,data,
            json.loads((base/'terrain_rules_used.json').read_text()),stage,budget,
            source_metadata=inspect_built_metadata(RAW,manifest))
        previews.extend(comparison_files)
        # The source is small, pinned, and local. Detect concurrent artifact edits.
        reviewed_observations(config,provenance)
    after=source_state()[1]
    if state != after:
        raise ValueError('Raw source or metadata changed during build')
    if identity(config,after)['base_assets'] != provenance['base_assets']:
        raise ValueError('Existing V2 assets changed during build')
    report=dict(schema_version=1,status='python_validated_pending_rust_loader',canonical_content_hash=total_hash,
        footprint='entire loaded V2: no additional crop',cells=len(cells),parents=len({c['macro_index'] for c in cells}),
        source_verification=verification,raw_preserved=True,v2_assets_preserved=True,terrain=terrain_report,
        population=pop_report,rivers=rivers['diagnostics'],places=place_report,python_export_validation=audit,
        reused_observation_evidence=v3,
        elapsed_seconds=time.perf_counter()-started,workspace_peak_bytes=budget.peak,minimum_free_bytes=budget.minimum_free,
        cache_reused=dict(terrain=terrain_cached,population=population_cached,rivers=rivers_cached),previews=previews,
        cargo_build_cache_bytes=tree_bytes(ROOT/'target'),historical_population=None)
    budget.write(stage/'validation.json',canonical(report))
    summary=f'''# Northern Italy candidate validation\n\nPython export validated; actual Rust loader and native renderer verification are reported separately.\n\n- Cells: {len(cells)}; loaded parents: {report['parents']}.\n- Content SHA-256: `{total_hash}`.\n- Modern population: {pop_report['modern_population']:.6f}; historical values unavailable.\n- Population coverage: {pop_report['population_valid_fraction']:.9%}; independent error: {pop_report['absolute_conservation_error']}.\n- Settlements: {pop_report['settlements']}.\n- Elapsed build: {report['elapsed_seconds']:.3f} seconds; observed workspace peak: {budget.peak} bytes.\n- Minimum observed free space: {budget.minimum_free} bytes.\n- Full detailed evidence and per-stage timings: `validation.json`.\n- Exact source fractions, coverage and classification reasons: `terrain-audit.json`.\n- Canonical shared river edges, unresolved optional sides and Po evidence: `candidate-rivers.json`.\n- Source hashes, fixed grid asset hashes and versioned config: `candidate-sources.json`.\n\nModern country masks leave UNASSIGNED contributions; population NoData is retained as missing coverage. No historical targets, bridge measurements, river combat effects, fine-resolution slopes or world-scale validation are claimed.\n'''
    budget.write(stage/'validation.md',summary.encode())
    output=output_path(args.output)
    if output.exists():
        previous=json.loads((output/'build_complete.json').read_text())
        if previous['canonical_content_hash'] != total_hash:
            raise ValueError(f'Existing candidate preserved. New validated build remains at {stage}; select a new --output directory to publish it.')
        validate(output)
        print('Repeat canonical content hash MATCH; existing candidate retained',flush=True)
        budget.write(WORK/'repeat-build.json',canonical(report))
    else:
        budget.check(); output.parent.mkdir(parents=True,exist_ok=True)
        stage.rename(output)  # one same-volume rename publishes the complete validated directory
    print(json.dumps(dict(output=str(output.relative_to(ROOT)),canonical_content_hash=total_hash,elapsed_seconds=report['elapsed_seconds'],storage=budget.check()),indent=2))


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation',nargs='?',choices=['plan','preflight','smoke','build','validate','preview','compare','reclassify'],default='plan')
    parser.add_argument('--variant',choices=['candidate','v3'],default='candidate')
    parser.add_argument('--config',type=Path)
    parser.add_argument('--output',type=Path)
    parser.add_argument('--urban-policy',type=Path,help='V3 policy JSON override; requires a separate output when content changes')
    parser.add_argument('--resume',action='store_true',help='Reuse only source/config/code-identical completed stage checkpoints')
    parser.add_argument('--version',action='version',version='Echelon candidate builder '+VERSION)
    args=parser.parse_args(argv)
    args.config = args.config or (V3_CONFIG if args.variant == 'v3' else CONFIG)
    args.output = args.output or (V3_OUTPUT if args.variant == 'v3' else OUTPUT)
    try:
        config=load_config(args.config,args.urban_policy)
        if args.operation in ('compare','reclassify') and config.get('scenario_version') != 3:
            raise ValueError('This operation requires --variant v3')
        output_path(args.output)
        budget=Budget(config); current=budget.check()
        manifest,state=source_state()
        from .candidate_grid import read_grid
        grid,cells,_=read_grid(inside(ROOT/config['grid_source']))
        if len(cells)!=config['expected_cells'] or len({c['macro_index'] for c in cells})!=config['expected_parents']:
            raise ValueError('Reviewed footprint counts changed')
        if args.operation in ('plan','preflight'):
            print(json.dumps(dict(status='READY',version=VERSION,cells=len(cells),parents=config['expected_parents'],grid=grid,
                source_files=len(state['files']),source_bytes=sum(v['bytes'] for v in state['files'].values()),
                storage=current,workspace_limit_bytes=budget.limit,minimum_free_bytes=budget.floor,
                estimated_candidate_workspace_bytes=100_000_000,estimate_is_not_measurement=True,
                network=False,dependencies='existing numpy rasterio fiona shapely pyproj',historical_population=None),indent=2))
            return 0
        WORK.mkdir(parents=True,exist_ok=True)
        temp=WORK/'temp';temp.mkdir(exist_ok=True)
        os.environ.update(GDAL_PAM_ENABLED='NO',PROJ_NETWORK='OFF',CPL_TMPDIR=str(temp),TMP=str(temp),TEMP=str(temp))
        if args.operation=='validate': print(json.dumps(validate(args.output),indent=2))
        elif args.operation=='preview': print(preview(args.output,budget))
        elif args.operation=='compare':
            from .urban_comparison import build_comparison, inspect_built_metadata
            source=reviewed_observations(config,identity(config,state))
            observed_grid,observed,_=read_grid(source)
            audits=json.loads((source/'terrain-audit.json').read_text(encoding='utf-8'))
            for cell in observed:
                cell['terrain_audit']=audits[str(cell['global_id'])]
            population=json.loads((source/'candidate-data.json').read_text(encoding='utf-8'))
            report,files=build_comparison(observed,observed_grid,population,
                json.loads((ROOT/config['grid_source']/'terrain_rules_used.json').read_text()),args.output,budget,
                source_metadata=inspect_built_metadata(RAW,manifest))
            print(json.dumps(dict(files=files,summary=[{k:p[k] for k in ('id','counts','urban_cells')} for p in report['policies']]),indent=2))
        elif args.operation=='smoke':
            from .candidate_terrain import build_terrain
            chosen=sorted({0,len(cells)//2,len(cells)-1,*[min(range(len(cells)),key=lambda i:abs(cells[i]['latitude']-lat)) for lat in (44.99,45.,45.01)]})
            runtime=dict(config,_check_budget=budget.check)
            runtime.setdefault('terrain_rules',json.loads((ROOT/config['grid_source']/'terrain_rules_used.json').read_text()))
            result=build_terrain([cells[i] for i in chosen],grid,RAW,manifest,runtime,WORK/'cache')
            budget.write(WORK/'smoke.json',canonical(dict(ids=[cells[i]['global_id'] for i in chosen],diagnostics=result[1])))
            print('Smoke passed:',[cells[i]['global_id'] for i in chosen])
        else: build(args,config,budget,manifest,state)
        return 0
    except KeyboardInterrupt:
        print('Interrupted. Complete identity-checked checkpoints retained; published candidate unchanged.',file=sys.stderr)
        return 130
    except (OSError,ValueError,KeyError,RuntimeError) as error:
        print('STOPPED: '+str(error),file=sys.stderr)
        return 2
