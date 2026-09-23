"""Package validated existing fitted river edges for display; never regenerate GIS.

Usage: python tools/package_northern_italy_rivers.py SOURCE_RIVERS V2_MAP OUTPUT
The input files remain read-only. All fitted edge records touching the unchanged
active footprint are copied verbatim, including review/unknown-width flags.
"""
import hashlib
import json
import math
from pathlib import Path
import struct
import sys


def package(source_dir, map_dir, output):
    source_path = source_dir / "northern_italy.rivers.json"
    raw = source_path.read_bytes()
    layer = json.loads(raw)
    complete = json.loads((source_dir / "river_build_complete.json").read_text(encoding="utf-8"))
    source_sha = hashlib.sha256(raw).hexdigest()
    assert complete["success"] and next(x["sha256"] for x in complete["files"] if x["name"] == source_path.name) == source_sha
    metadata = json.loads((map_dir / "northern_italy_metadata.json").read_text(encoding="utf-8"))
    binary = (map_dir / "northern_italy.echmap").read_bytes()
    header = struct.unpack_from("<8s10I11d64s64s", binary)
    assert header[:5] == (b"ECHMAP02", 2, 264, 168, 32)
    assert len(binary) == header[2] + header[7] * header[3] + header[8] * header[4] + header[9] * 4
    ids = [struct.unpack_from("<I", binary, header[2] + i * header[3])[0] for i in range(header[7])]
    assert ids == sorted(set(ids))
    active = set(ids)
    assert layer["terrain_map_sha256"] == metadata["source_provenance"]["original_map_sha256"]
    assert layer["active_hex_ids_sha256"] == hashlib.sha256(b"".join(struct.pack("<I", i) for i in ids)).hexdigest()
    assert layer["format"] == "ECHELON_RIVER_EDGES_1" and layer["movement_ready"] is False and not layer["crossings"]
    grid = layer["grid"]
    assert header[5:7] == (grid["columns"], grid["rows"])
    for binary_index, name in [(11, "earth_radius_m"), (12, "true_scale_latitude_deg"), (13, "minimum_latitude_deg"), (14, "maximum_latitude_deg"), (15, "side_projected_m"), (16, "x_origin_m"), (17, "y_origin_m")]:
        assert abs(header[binary_index] - grid[name]) < 1e-7, name
    assert grid["side_names"] == ["NE", "NW", "W", "SW", "SE", "E"]
    offsets = [(1, 1), (0, 2), (-1, 1), (-1, -1), (0, -2), (1, -1)]
    assert grid["corner_offset_units"] == [list(p) for p in offsets]
    corners = {c["corner_id"]: c for c in layer["corners"]}
    assert len(corners) == len(layer["corners"])
    assert len({e["edge_id"] for e in layer["edges"]}) == len(layer["edges"])
    for c in corners.values():
        assert c["corner_id"] == f"v:{c['lattice_x']}:{c['lattice_y']}"
        assert abs(c["x_projected_m"] - (grid["x_origin_m"] + c["lattice_x"] * grid["corner_x_unit_m"])) < 1e-6
        assert abs(c["y_projected_m"] - (grid["y_origin_m"] + c["lattice_y"] * grid["corner_y_unit_m"])) < 1e-6
    for edge in layer["edges"]:
        a, b = [corners[k] for k in edge["corner_ids"]]
        assert abs(math.hypot(a["x_projected_m"] - b["x_projected_m"], a["y_projected_m"] - b["y_projected_m"]) - grid["side_projected_m"]) < 1e-6
        assert len(edge["cells"]) in (1, 2)
        assert edge["active_in_map"] == any(c["global_hex_id"] in active for c in edge["cells"])
        assert edge["movement_ready"] is False
        for c in edge["cells"]:
            row, col = divmod(c["global_hex_id"], grid["columns"])
            vertices = [(2 * col + (row & 1) + dx, 3 * row + dy) for dx, dy in offsets]
            assert sorted([vertices[c["side"]], vertices[(c["side"] + 1) % 6]]) == sorted([(a["lattice_x"], a["lattice_y"]), (b["lattice_x"], b["lattice_y"])])
            assert c["active"] == (c["global_hex_id"] in active)
        if len(edge["cells"]) == 2:
            assert (edge["cells"][0]["side"] + 3) % 6 == edge["cells"][1]["side"]
    edges = [e for e in layer["edges"] if e["active_in_map"]]
    assert all(len(e["cells"]) == 2 for e in edges)
    corner_ids = {c for e in edges for c in e["corner_ids"]}
    way_ids = {w for e in edges for w in e["source_way_ids"]}
    result = {k: layer[k] for k in ["exporter_version", "grid", "grid_hash_sha256", "terrain_map_sha256", "active_hex_ids_sha256", "source_manifests", "attribution", "review_required", "movement_ready", "crossings", "grid_scope", "limitations"]}
    result.update(format="ECHELON_RIVER_DISPLAY_1", source_format=layer["format"], source_layer_sha256=source_sha,
                  target_map_sha256=hashlib.sha256(binary).hexdigest(), active_global_ids=ids,
                  packaging_note="Verbatim fitted edges touching the unchanged V2 micro grid; unused halo edges and source audit records omitted. Source geometry remains unverified. Symbolic display only.",
                  corners=[c for c in layer["corners"] if c["corner_id"] in corner_ids], edges=edges,
                  sources=[s for s in layer["sources"] if s["osm_way_id"] in way_ids])
    report = json.loads((source_dir / "river_report.json").read_text(encoding="utf-8"))
    result["source_summary"] = {k: report[k] for k in ["source_way_count", "candidate_way_count", "reaches_total", "reaches_routed", "reaches_unmapped", "unique_routed_edges", "edges_touching_active_map", "min_width_m", "max_offset_projected_m"]}
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(result, ensure_ascii=False, separators=(",", ":"), allow_nan=False) + "\n", encoding="utf-8")
    print(f"Validated and packaged {len(edges)} fitted edges, {len(corner_ids)} corners, {len(way_ids)} source references; {output.stat().st_size} bytes.")


if __name__ == "__main__":
    if len(sys.argv) != 4:
        raise SystemExit(__doc__)
    package(*(Path(p) for p in sys.argv[1:]))
