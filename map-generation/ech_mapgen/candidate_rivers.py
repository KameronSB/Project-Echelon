"""Offline HydroRIVERS fitting on the *loaded* V2 exact shared-side lattice.

Version 1.0.0. The graph is regional, with a processing halo; no global grid is
allocated. Source NEXT_DOWN joins, not proximity between rivers, define junctions.
Minor/unrepresentable tributaries are explicitly omitted. Mandatory Po fitting
fails closed. Distances are in the existing V2 projected coordinate system.
"""
from __future__ import annotations

from collections import defaultdict
import hashlib
import heapq
import json
import math
from pathlib import Path
import time
import tempfile
import zipfile

import fiona
from shapely.geometry import LineString, Point, Polygon, mapping, shape
from shapely.ops import transform, unary_union

VERSION = "1.0.0"
OFFSETS = ((1, 1), (0, 2), (-1, 1), (-1, -1), (0, -2), (1, -1))


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False,
                      allow_nan=False).encode("utf-8")


def corner_id(node):
    return f"v:{node[0]}:{node[1]}"


def edge_id(edge):
    a, b = sorted(edge)
    return f"e:{a[0]}:{a[1]}:{b[0]}:{b[1]}"


def _check(config):
    callback = config.get("_check_budget")
    if callback:
        callback()


def river_grid(header):
    """Keep the exact imported projection constants, including its origin."""
    side = header["projected_micro_side_m"]
    return dict(schema="echelon-spherical-mercator-odd-r-v1",
                columns=header["columns"], rows=header["rows"],
                side_projected_m=side, earth_radius_m=header["earth_radius_m"],
                true_scale_latitude_deg=header["true_scale_latitude_deg"],
                minimum_latitude_deg=header["minimum_latitude_deg"],
                maximum_latitude_deg=header["maximum_latitude_deg"],
                x_origin_m=header["origin_x_m"], y_origin_m=header["origin_y_m"],
                orientation="pointy", row_direction="north", offset="odd-r",
                side_names=["NE", "NW", "W", "SW", "SE", "E"],
                corner_offset_units=OFFSETS,
                corner_x_unit_m=side * math.sqrt(3) / 2,
                corner_y_unit_m=side / 2)


class SharedGraph:
    """Exact integer corners and reciprocal side incidences, plus a bounded halo."""
    def __init__(self, cells, grid, halo=6):
        self.grid = grid
        self.active = {int(c["global_id"]) for c in cells}
        self.positions = {}
        self.incidences = defaultdict(list)
        columns = grid["columns"]
        for row in range(max(0, min(c["row"] for c in cells) - halo),
                         min(grid["rows"], max(c["row"] for c in cells) + halo + 1)):
            for col in range(max(0, min(c["col"] for c in cells) - halo),
                             min(columns, max(c["col"] for c in cells) + halo + 1)):
                gid = row * columns + col
                nodes = [(2 * col + (row & 1) + dx, 3 * row + dy) for dx, dy in OFFSETS]
                for node in nodes:
                    self.positions[node] = (
                        grid["x_origin_m"] + node[0] * grid["corner_x_unit_m"],
                        grid["y_origin_m"] + node[1] * grid["corner_y_unit_m"])
                for side in range(6):
                    pair = tuple(sorted((nodes[side], nodes[(side + 1) % 6])))
                    self.incidences[pair].append(dict(global_hex_id=gid, side=side,
                                                     active=gid in self.active))
        self.incidences = {edge: sorted(values, key=lambda x: x["global_hex_id"])
                           for edge, values in self.incidences.items() if len(values) == 2}
        self.adjacency = defaultdict(list)
        for a, b in sorted(self.incidences):
            self.adjacency[a].append(b)
            self.adjacency[b].append(a)
        self.positions = {n: p for n, p in self.positions.items() if n in self.adjacency}
        xs, ys = zip(*self.positions.values())
        self.bounds = min(xs), min(ys), max(xs), max(ys)

    def nearest(self, xy, forbidden=()):
        blocked = set(forbidden)
        return min((n for n in self.positions if n not in blocked),
                   key=lambda n: (math.dist(xy, self.positions[n]), n))

    def route(self, line, start, end, displacement, forbidden_nodes=(), forbidden_edges=()):
        """One continuous least-cost side path; every edge stays in the corridor.

        Both vertices and quarter-edge samples bound displacement. The extra
        quarter-side Lipschitz margin gives a conservative continuous bound.
        Other reaches may meet only at an explicitly shared topology endpoint.
        """
        if start == end:
            raise ValueError("source topology endpoints collapse to one lattice corner")
        blocked_nodes = set(forbidden_nodes) - {start, end}
        blocked_edges = set(forbidden_edges)
        envelope = line.buffer(displacement)
        allowed = {n for n, xy in self.positions.items()
                   if n not in blocked_nodes and envelope.covers(Point(xy))}
        if start not in allowed or end not in allowed:
            raise ValueError("topology endpoint exceeds fitting displacement")
        queue = [(0.0, start)]
        distances = {start: 0.0}
        parent = {}
        side = self.grid["side_projected_m"]
        costs = {}
        while queue:
            cost, node = heapq.heappop(queue)
            if cost != distances.get(node):
                continue
            if node == end:
                path = [end]
                while path[-1] != start:
                    path.append(parent[path[-1]])
                return list(reversed(path))
            for other in sorted(self.adjacency[node]):
                edge = tuple(sorted((node, other)))
                if other not in allowed or edge in blocked_edges:
                    continue
                if edge not in costs:
                    a, b = self.positions[node], self.positions[other]
                    offsets = [line.distance(Point(a[0] + (b[0] - a[0]) * t,
                                                   a[1] + (b[1] - a[1]) * t))
                               for t in (0, .25, .5, .75, 1)]
                    costs[edge] = (side * (1 + 4 * sum(offsets) / (5 * displacement))
                                   if max(offsets) + side / 8 <= displacement else math.inf)
                new_cost = cost + costs[edge]
                if new_cost < distances.get(other, math.inf):
                    distances[other] = new_cost
                    parent[other] = node
                    heapq.heappush(queue, (new_cost, other))
        raise ValueError("no connected side path within displacement and topology constraints")


def _projection(grid):
    radius = grid["earth_radius_m"] * math.cos(math.radians(grid["true_scale_latitude_deg"]))
    def forward(x, y, z=None):
        return radius * math.radians(x), radius * math.log(math.tan(math.pi / 4 + math.radians(y) / 2))
    def inverse(x, y):
        return math.degrees(x / radius), math.degrees(2 * math.atan(math.exp(y / radius)) - math.pi / 2)
    return forward, inverse


def _regional_sources(raw_root, manifest, bbox, cache_dir, config):
    _check(config)
    raw_root = Path(raw_root).resolve()
    repository = raw_root.parents[2]
    cache_dir = Path(cache_dir).resolve()
    if not cache_dir.is_relative_to(repository) or cache_dir.is_relative_to(raw_root):
        raise ValueError("river cache must stay in the checkout and outside raw data")
    entry = manifest["assets"]["hydrorivers-v10-global"]
    asset = entry["asset"]
    source_hash = entry["sha256"]
    identity = dict(schema=1, source_sha256=source_hash, bbox=list(bbox),
                    method="fiona-vsizip-bbox-complete-features-v1")
    digest = hashlib.sha256(canonical(identity)).hexdigest()
    cache = Path(cache_dir) / f"hydrorivers-{digest}.json"
    started = time.monotonic()
    if cache.exists():
        cached = json.loads(cache.read_text(encoding="utf-8"))
        if (cached["identity"] != identity or cached.get("features_sha256") !=
                hashlib.sha256(canonical(cached["features"])).hexdigest()):
            raise ValueError("river regional cache identity mismatch")
        return cached["features"], source_hash, dict(cache_hit=True, seconds=time.monotonic()-started,
                                                   regional_cache_bytes=cache.stat().st_size)
    archive = (Path(raw_root) / asset["relative_path"]).resolve(strict=True)
    if not archive.is_relative_to(raw_root):
        raise ValueError("HydroRIVERS source escapes raw store")
    with zipfile.ZipFile(archive) as source:
        members = [n for n in source.namelist() if n.lower().endswith(".shp")]
    if len(members) != 1:
        raise ValueError("expected one documented HydroRIVERS shapefile")
    features = []
    with fiona.Env(GDAL_DISABLE_READDIR_ON_OPEN="EMPTY_DIR", PROJ_NETWORK="OFF",
                   CPL_VSIL_CURL_ALLOWED_EXTENSIONS="", SHAPE_RESTORE_SHX="NO"):
        with fiona.open(f"zip://{archive.as_posix()}!{members[0]}", mode="r") as source:
            required = {"HYRIV_ID", "NEXT_DOWN", "MAIN_RIV", "DIS_AV_CMS", "ORD_STRA"}
            if source.crs.to_epsg() != 4326 or not required.issubset(source.schema["properties"]):
                raise ValueError("HydroRIVERS schema or CRS changed")
            for index, feature in enumerate(source.filter(bbox=bbox)):
                if index % 1000 == 0:
                    _check(config)
                geom = shape(feature["geometry"])
                if geom.is_empty or not geom.is_valid or geom.geom_type != "LineString":
                    raise ValueError("invalid HydroRIVERS regional geometry")
                features.append(dict(properties=dict(feature["properties"]), geometry=mapping(geom)))
    features.sort(key=lambda f: int(f["properties"]["HYRIV_ID"]))
    _check(config)
    cache.parent.mkdir(parents=True, exist_ok=True)
    payload = canonical(dict(identity=identity, features=features,
                             features_sha256=hashlib.sha256(canonical(features)).hexdigest()))
    if len(payload) > 40_000_000:
        raise ValueError("regional river cache exceeds 40 MB sub-budget")
    callback = config.get("_check_budget")
    if callback:
        try:
            callback(len(payload))
        except TypeError:
            callback()
    with tempfile.NamedTemporaryFile(prefix=cache.name+'.',suffix='.partial',dir=cache.parent,delete=False) as stream:
        partial = Path(stream.name)
        stream.write(payload)
    _check(config)
    partial.replace(cache)
    return features, source_hash, dict(cache_hit=False, seconds=time.monotonic()-started,
                                       regional_cache_bytes=len(payload),
                                       archive_access="one archive-backed bbox filter; compressed seek/index costs included; driver index use not instrumented")


def _po_seed(reaches, old_layer, forward, maximum_distance):
    """Identify a named seed from checked-in OSM evidence, then use NEXT_DOWN.

    The westernmost named Po side is upstream of Turin; choose the nearest
    source line to its midpoint, with an ambiguity check. No flow-size naming.
    """
    sources = {s["osm_way_id"] for s in old_layer["sources"] if s.get("name") == "Po"}
    corners = {c["corner_id"]: c for c in old_layer["corners"]}
    edges = [e for e in old_layer["edges"] if sources.intersection(e["source_way_ids"])]
    if not edges:
        raise ValueError("reviewed Po naming evidence missing")
    edge = min(edges, key=lambda e: (
        sum(corners[c]["longitude"] for c in e["corner_ids"]) / 2, e["edge_id"]))
    xy = tuple(sum(corners[c][key] for c in edge["corner_ids"]) / 2
               for key in ("longitude", "latitude"))
    point = Point(forward(*xy))
    distances = sorted((r["line"].distance(point), rid) for rid, r in reaches.items())
    distance, seed = distances[0]
    if distance > maximum_distance:
        raise ValueError("no HydroRIVERS seed near named Po evidence")
    # All nearly tied candidates must drain through the selected seed. Otherwise
    # the coarse naming evidence cannot distinguish unrelated parallel channels.
    alternatives = [rid for d, rid in distances if d <= distance + 100]
    if any(seed not in _downstream(reaches, rid) and rid not in _downstream(reaches, seed)
           for rid in alternatives):
        raise ValueError("ambiguous Po seed: nearby disconnected HydroRIVERS channels")
    evidence = dict(type="checked_in_named_osm_side_and_hydrorivers_next_down",
                    source="assets/scenarios/northern_italy/rivers.json",
                    osm_way_ids=sorted(sources.intersection(edge["source_way_ids"])),
                    edge_id=edge["edge_id"], longitude=xy[0], latitude=xy[1],
                    seed_hyriv_id=seed, seed_distance_projected_m=round(distance, 6),
                    next_nearest_distance_projected_m=round(distances[1][0], 6),
                    near_tied_ids_same_downstream_chain=alternatives,
                    limitations="existing coarse OSM naming evidence; upstream continuation not inferred from discharge")
    return seed, evidence


def _downstream(reaches, seed):
    result, seen = [], set()
    while seed in reaches:
        if seed in seen:
            raise ValueError("HydroRIVERS NEXT_DOWN cycle")
        result.append(seed)
        seen.add(seed)
        seed = int(reaches[seed]["properties"]["NEXT_DOWN"])
    return result


def _chain_line(reaches, ids):
    coordinates = []
    for rid in ids:
        points = list(reaches[rid]["line"].coords)
        if coordinates and math.dist(coordinates[-1], points[0]) > 5:
            raise ValueError(f"HydroRIVERS NEXT_DOWN geometry discontinuity at {rid}")
        coordinates.extend(points if not coordinates else points[1:])
    return LineString(coordinates)


def _published_runs(graph, path):
    runs, current = [], []
    for a, b in zip(path, path[1:]):
        active = any(c["active"] for c in graph.incidences[tuple(sorted((a, b)))])
        if active:
            if not current:
                current = [a]
            current.append(b)
        elif current:
            runs.append(current)
            current = []
    if current:
        runs.append(current)
    return runs


def _validate_fit(line, graph, path, displacement):
    """Validate both directions, including a conservative source-segment bound."""
    fitted = LineString([graph.positions[n] for n in path])
    coordinates = list(line.coords)
    largest_segment = max(math.dist(a, b) for a, b in zip(coordinates, coordinates[1:]))
    reverse_bound = max(fitted.distance(Point(xy)) for xy in coordinates) + largest_segment / 2
    if reverse_bound > displacement:
        raise ValueError("source-to-fitted displacement exceeds bound (including source-segment margin)")
    return dict(source_to_fit_bound_projected_m=round(reverse_bound, 6),
                vertex_hausdorff_projected_m=round(line.hausdorff_distance(fitted), 6),
                fitted_length_projected_m=round(fitted.length, 6),
                source_length_projected_m=round(line.length, 6))


def build_rivers(cells, header, raw_root, manifest, config, cache_dir):
    """Return canonical sidecar, separate timing/validation, and diagnostic source geometry."""
    started = time.monotonic()
    policy = config.get("rivers", {})
    halo = int(policy.get("halo_cells", 7))
    displacement = float(policy.get("maximum_displacement_projected_m", 6000))
    min_discharge = float(policy.get("minimum_discharge_m3_s", 100))
    grid = river_grid(header)
    graph = SharedGraph(cells, grid, halo)
    forward, inverse = _projection(grid)
    lo, hi = inverse(*graph.bounds[:2]), inverse(*graph.bounds[2:])
    bbox = lo + hi
    features, source_hash, access = _regional_sources(raw_root, manifest, bbox, cache_dir, config)
    reaches = {int(f["properties"]["HYRIV_ID"]):
               dict(properties=f["properties"], line=transform(forward, shape(f["geometry"])),
                    geometry=f["geometry"]) for f in features}
    repository = Path(raw_root).resolve().parents[2]
    evidence_path = repository / "assets/scenarios/northern_italy/rivers.json"
    evidence_bytes = evidence_path.read_bytes()
    old_layer = json.loads(evidence_bytes)
    v2_active = set(old_layer["active_global_ids"])
    if not graph.active.issubset(v2_active):
        raise ValueError("river candidate contains cells outside loaded V2 footprint")
    seed, evidence = _po_seed(reaches, old_layer, forward, displacement)
    evidence["source_sha256"] = hashlib.sha256(evidence_bytes).hexdigest()
    po = _downstream(reaches, seed)
    if len(po) < 2:
        raise ValueError("mandatory Po source chain incomplete")
    selected = {rid for rid, r in reaches.items()
                if float(r["properties"]["DIS_AV_CMS"]) >= min_discharge}
    selected.update(po)
    po_set = set(po)
    # Retain only tributaries whose complete regional downstream chain joins Po
    # or reaches the processing-halo boundary. Never bridge a missing NEXT_DOWN.
    upstream = defaultdict(list)
    for rid in selected:
        downstream = int(reaches[rid]["properties"]["NEXT_DOWN"])
        if downstream in selected:
            upstream[downstream].append(rid)
    # Mandatory Po is routed as one continuous line. Tributaries terminate at
    # their actual source confluence, snapped onto this path, before routing.
    po_line = _chain_line(reaches, po)
    po_path = graph.route(po_line, graph.nearest(po_line.coords[0]),
                          graph.nearest(po_line.coords[-1]), displacement)
    po_quality = _validate_fit(po_line, graph, po_path, displacement)
    active_domain = unary_union([
        Polygon([graph.positions[(2 * c["col"] + (c["row"] & 1) + dx, 3 * c["row"] + dy)]
                 for dx, dy in OFFSETS]) for c in cells])
    # Naming starts where local evidence begins. It must already be outside the
    # candidate: an interior source truncation cannot masquerade as a crop entry.
    if active_domain.contains(Point(po_line.coords[0])):
        raise ValueError("mandatory Po naming seed starts inside candidate; reviewed upstream evidence required")
    if active_domain.contains(Point(po_line.coords[-1])) and reaches[po[-1]]["properties"]["NEXT_DOWN"]:
        raise ValueError("mandatory Po source chain ends unresolved inside candidate")
    routed = [(po, po_path, "Po", po_quality)]
    used_nodes = set(po_path)
    used_edges = {tuple(sorted(pair)) for pair in zip(po_path, po_path[1:])}
    omitted = []
    done = set(po)
    # Process downstream ends first, so every accepted tributary joins an
    # already fitted receiving path. Independent major networks are separate.
    pending = selected - done
    junction_paths = {rid: po_path for rid in po}
    while pending:
        _check(config)
        ends = sorted(rid for rid in pending
                      if int(reaches[rid]["properties"]["NEXT_DOWN"]) not in pending)
        if not ends:
            raise ValueError("cycle in selected river topology")
        for end in ends:
            chain = [end]
            while True:
                parents = sorted(r for r in upstream[chain[-1]] if r in pending)
                if len(parents) != 1:
                    break
                chain.append(parents[0])
            chain.reverse()
            pending.difference_update(chain)
            receiver = int(reaches[end]["properties"]["NEXT_DOWN"])
            try:
                line = _chain_line(reaches, chain)
                a = graph.nearest(line.coords[0], used_nodes)
                if receiver in junction_paths:
                    if math.dist(line.coords[-1], reaches[receiver]["line"].coords[0]) > 5:
                        raise ValueError("HydroRIVERS tributary source confluence is discontinuous")
                    receiver_path = junction_paths[receiver]
                    b = min(receiver_path, key=lambda n: (math.dist(line.coords[-1], graph.positions[n]), n))
                    # Only the genuine receiving reach may be approached at
                    # this endpoint; independent paths cannot touch elsewhere.
                    if math.dist(line.coords[-1], graph.positions[b]) > displacement:
                        raise ValueError("receiver confluence exceeds displacement")
                elif receiver in selected:
                    raise ValueError("receiving selected reach could not be represented")
                else:
                    b = graph.nearest(line.coords[-1], used_nodes)
                path = graph.route(line, a, b, displacement, used_nodes - {b}, used_edges)
                quality = _validate_fit(line, graph, path, displacement)
                routed.append((chain, path, None, quality))
                used_nodes.update(path)
                used_edges.update(tuple(sorted(pair)) for pair in zip(path, path[1:]))
                for rid in chain:
                    junction_paths[rid] = path
                done.update(chain)
            except ValueError as error:
                omitted.append(dict(hydroriver_ids=chain, reason=str(error), mandatory=False))
    records = {}
    mandatory_paths = []
    active_source_ids = set()
    used = set()
    chain_records = []
    for ids, path, name, quality in routed:
        runs = _published_runs(graph, path)
        if not runs:
            continue
        active_source_ids.update(ids)
        terminal = int(reaches[ids[-1]]["properties"]["NEXT_DOWN"])
        chain_records.append(dict(hydroriver_ids=ids, name=name,
                                  start_status=("candidate_boundary_entry" if not active_domain.contains(Point(reaches[ids[0]]["line"].coords[0]))
                                                else "selected_network_threshold_start"),
                                  end_status=("source_terminal" if not terminal else
                                              ("retained_source_confluence" if terminal in done else
                                               ("processing_halo_exit" if terminal not in reaches else "selection_threshold_exit"))),
                                  published_run_count=len(runs), fitting_validation=quality))
        for run in runs:
            if name == "Po":
                mandatory_paths.append(dict(name="Po", corner_ids=[corner_id(n) for n in run],
                                            hydroriver_ids=ids,
                                            start_status="candidate_boundary_entry",
                                            end_status="candidate_boundary_exit"))
            for a, b in zip(run, run[1:]):
                edge = tuple(sorted((a, b)))
                if edge in records:
                    raise ValueError("unrelated river chains shared an edge")
                # Source references are local to this edge, bounded by fitting
                # displacement; consecutive source reaches can contribute.
                geometry = LineString([graph.positions[a], graph.positions[b]])
                local_ids = [rid for rid in ids if reaches[rid]["line"].distance(geometry) <= displacement]
                if not local_ids:
                    raise ValueError("fitted edge has no local source reference")
                discharge = max(float(reaches[r]["properties"]["DIS_AV_CMS"]) for r in local_ids)
                records[edge] = dict(edge_id=edge_id(edge), corner_ids=[corner_id(n) for n in edge],
                                     cells=graph.incidences[edge], hydroriver_ids=sorted(local_ids),
                                     river_class=3 if discharge >= 500 else (2 if discharge >= 100 else 1),
                                     flow_from_corner_id=corner_id(a), flow_to_corner_id=corner_id(b),
                                     width_m=None, bridge_state="unknown",
                                     boundary_kind=("interior" if all(c["active"] for c in graph.incidences[edge])
                                                    else ("candidate_subset_omission" if all(c["global_hex_id"] in v2_active for c in graph.incidences[edge])
                                                          else "existing_v2_boundary")))
                used.update(edge)
    if not mandatory_paths:
        raise ValueError("mandatory Po has no published active shared edges")
    unresolved = []
    failed_ids = sorted({rid for omission in omitted for rid in omission["hydroriver_ids"]})
    if failed_ids:
        failed_lines = {rid: reaches[rid]["line"] for rid in failed_ids}
        failed_envelope = unary_union(list(failed_lines.values())).buffer(displacement)
        for edge, incidences in sorted(graph.incidences.items()):
            if edge in records or not any(c["active"] for c in incidences):
                continue
            geometry = LineString([graph.positions[n] for n in edge])
            if not failed_envelope.intersects(geometry):
                continue
            references = sorted(rid for rid, line in failed_lines.items()
                                if line.distance(geometry) <= displacement)
            if references:
                unresolved.append(dict(cells=incidences, hydroriver_ids=references,
                                       reason="selected_source_fit_failed"))
                active_source_ids.update(references)
    corners = []
    for node in sorted(used):
        x, y = graph.positions[node]
        longitude, latitude = inverse(x, y)
        corners.append(dict(corner_id=corner_id(node), lattice_x=node[0], lattice_y=node[1],
                            x_projected_m=x, y_projected_m=y, longitude=longitude, latitude=latitude))
    sources = []
    for rid in sorted(active_source_ids):
        p = reaches[rid]["properties"]
        sources.append(dict(hyriv_id=rid, next_down=int(p["NEXT_DOWN"]), main_riv=int(p["MAIN_RIV"]),
                            dis_av_cms=float(p["DIS_AV_CMS"]), ord_stra=int(p["ORD_STRA"]),
                            name="Po" if rid in po_set else None,
                            name_evidence=evidence if rid in po_set else None,
                            source_attributes=p))
    layer = dict(format="ECHELON_CANDIDATE_RIVERS_1", schema_version=1, generator_version=VERSION,
                 grid=grid, active_global_ids=sorted(graph.active), source_sha256=source_hash,
                 complete_for_selection=True, mandatory_po_complete=True, corners=corners,
                 edges=[records[e] for e in sorted(records)], sources=sources,
                 unresolved_edges=unresolved,
                 mandatory_paths=mandatory_paths, chains=chain_records,
                 selection=dict(minimum_discharge_m3_s=min_discharge, mandatory_named_network="Po",
                                halo_cells=halo, maximum_displacement_projected_m=displacement,
                                river_class_policy="discharge proxy: 1 <100, 2 100..499.999, 3 >=500 m3/s; no measured width",
                                omission_policy="below-threshold non-Po rivers are outside query scope; selected fit failures have explicit unresolved side corridors",
                                completeness="every requested major/Po reach is fitted or reported unresolved; mandatory Po must be entirely fitted"),
                 omitted_selected_chains=omitted,
                 limitations=["HydroRIVERS modern hydrography; no bridge or width observations",
                              "Names inherit one checked-in named OSM seed through NEXT_DOWN",
                              "Unselected minor rivers are outside the candidate query coverage",
                              "Lake-through source paths retained; water polygons do not invent river links"],
                 attribution="HydroRIVERS v1; Lehner and Grill (2013); HydroSHEDS licence. Po naming evidence: OpenStreetMap contributors ODbL 1.0.")
    diagnostics = dict(source_reaches_in_halo=len(reaches), selected_reaches=len(selected),
                       routed_reaches=len(done), omitted_below_threshold=len(reaches)-len(selected),
                       omitted_selected_chains=omitted, published_edges=len(records),
                       unresolved_edges=len(unresolved),
                       mandatory_po_paths=len(mandatory_paths), mandatory_po_reaches=len(po),
                       halo_bounds_degrees=bbox, processing_seconds=time.monotonic()-started,
                       archive_access=access, po_evidence=evidence,
                       no_parallel_spurious_links=True, canonical_edge_unique=True,
                       boundary_edges=sum(not all(c["active"] for c in e["cells"]) for e in records.values()))
    geographic = dict(type="FeatureCollection", diagnostic_only=True, features=[
        dict(type="Feature", geometry=reaches[rid]["geometry"],
             properties=dict(hyriv_id=rid, selected=rid in selected, routed=rid in done,
                             name="Po" if rid in po_set else None))
        for rid in sorted(reaches) if rid in selected])
    return dict(rivers=layer, diagnostics=diagnostics, geographic=geographic)
