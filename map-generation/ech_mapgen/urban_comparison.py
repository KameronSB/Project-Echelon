"""Audit the existing hybrid Built proxy and compare urban rules offline.

This consumes immutable, verified per-hex observations. It does not read raw
rasters, change source fractions, create population, or publish a scenario.
"""

from __future__ import annotations

import collections
from copy import deepcopy
import html
import json
import math
import zipfile

import rasterio
import shapely

from .candidate_grid import projected_polygon
from .candidate_terrain import classify, combine_cover, source_path

VERSION = "0.1.0"
VARIANTS = (
    ("existing_10_35_nonwater", "Existing 10 / 35% non-water", None, .10, .35),
    ("10_35_whole_hex", "10 / 35% whole hex", "whole_hex", .10, .35),
    ("35_55_whole_hex", "35 / 55% whole hex", "whole_hex", .35, .55),
    ("40_60_whole_hex", "40 / 60% whole hex", "whole_hex", .40, .60),
    ("50_70_whole_hex", "50 / 70% whole hex", "whole_hex", .50, .70),
    ("40_60_nonwater", "40 / 60% non-water", "nonwater", .40, .60),
)


def inspect_built_metadata(raw_root, manifest):
    """Read source metadata only: no pixels, extraction, copying or network."""
    key = "ghs_built_s-2020-1000"
    path = source_path(raw_root, manifest, key)
    with zipfile.ZipFile(path) as archive:
        members = [name for name in archive.namelist() if name.endswith(".tif")]
    if len(members) != 1:
        raise ValueError("Ambiguous GHSL built source")
    with rasterio.Env(GDAL_PAM_ENABLED="NO", PROJ_NETWORK="OFF"):
        with rasterio.open("zip://" + path.as_posix() + "!" + members[0]) as source:
            metadata = dict(source_key=key, source_sha256=manifest["assets"][key]["sha256"],
                crs=source.crs.to_string(), pixel_size=list(source.res), dtype=source.dtypes[0],
                nodata=source.nodata, scale=source.scales[0], offset=source.offsets[0],
                embedded_band_units=source.units[0], area_or_point=source.tags().get("AREA_OR_POINT"),
                documented_units="square metres of built-up surface per source cell",
                units_evidence="publisher product documentation; raster band units tag is absent",
                source_reference="https://human-settlement.emergency.copernicus.eu/ghs_buS2023.php",
                pixel_reads=0)
    if (metadata["crs"] != "ESRI:54009" or metadata["pixel_size"] != [1000., 1000.]
            or metadata["nodata"] != 4294967295 or metadata["scale"] != 1 or metadata["offset"] != 0):
        raise ValueError("GHSL built source metadata no longer matches observation contract")
    return metadata


def _category(cell):
    if cell["special_surface_id"]:
        return "water" if cell["special_surface_id"] == 1 else "snow"
    return ("natural", "town", "city")[cell["urban_id"]]


def audit_observations(cells):
    """Reproduce the source conversion exactly and retain both denominators."""
    result, winners = {}, collections.Counter()
    maximum_error = 0.
    for cell in sorted(cells, key=lambda c: c["global_id"]):
        audit = cell["terrain_audit"]
        channels = audit["source_channel_fractions"]
        water = audit["gshhg_water_fraction"]
        ghsl = audit["built_fraction"]
        final, _ = combine_cover(channels, water, ghsl)
        error = abs(final["built"] - cell["built_fraction"])
        if error > 1e-10:
            raise ValueError(f"Stored Built does not match source conversion: {cell['global_id']}")
        maximum_error = max(error, maximum_error)
        esa_land = math.fsum(value for key, value in channels.items() if key != "water")
        esa_adjusted = channels["built"] * (1 - water) / esa_land if esa_land > 1e-12 else 0.
        winner = "esa_adjusted" if esa_adjusted > ghsl else "ghsl" if ghsl > esa_adjusted else "equal"
        winners[winner] += 1
        result[cell["global_id"]] = dict(global_id=cell["global_id"],
            esa_urban_class_fraction=channels["built"], esa_water_fraction=channels["water"],
            esa_urban_after_water_adjustment=esa_adjusted, ghsl_built_area_m2=audit["built_area_m2"],
            ghsl_built_whole_hex_fraction=ghsl, combined_built_whole_hex_fraction=cell["built_fraction"],
            combined_built_nonwater_fraction=cell["built_fraction"] / (1-water) if water < 1-1e-12 else None,
            water_fraction=water, landcover_coverage=audit["landcover_coverage"],
            ghsl_built_coverage=audit["built_coverage"], unknown_class_fraction=audit["unknown_class_fraction"],
            combined_source_winner=winner)
    return result, dict(
        formula="B = min(1-W, max(E*(1-W)/L, G)); E=ESA urban class area/whole hex; L=sum of ESA non-water fractions; W=GSHHG water area/whole hex; G=GHSL allocated built-up m2/whole hex Mollweide area",
        zero_observed_land="ESA adjusted urban term is zero if L is zero; documented grass/shrub land proxy is separate",
        ui_value="Old Built readout is round(100*B); old classification compares B/(1-W), not the displayed whole-hex value",
        esa_semantics="C3S/ESA CCI 2020 class190 urban land-cover pixel area; not measured building footprint",
        ghsl_semantics="GHS-BUILT-S R2023A 2020 interpolated built-up surface square metres per 1000m Mollweide source cell",
        ghsl_allocation="sum(pixel built-up m2 * hex/pixel overlap area / 1000000) / entire hex area in source Mollweide",
        hybrid_semantics="Candidate-only urban envelope proxy: maximum of differently defined urban/built observations, capped by non-water area; not a measured building-coverage percentage",
        area_denominators="ESA/GSHHG use EPSG:3035 area; GHSL uses source Mollweide; each fraction uses the entire same hex footprint in its respective area CRS",
        missing_data="ESA incomplete/unknown coverage rejects source build. GHSL missing pixels contribute no observed built area and remain in full-hex denominator; coverage is retained, never renormalised. V3 rejects incomplete coverage.",
        population_independent="Neither GeoNames population nor GHS-POP residents enter Built or urban classification",
        source_epoch=2020,
        source_winner_counts=dict(winners), maximum_stored_formula_error=maximum_error,
        minimum_landcover_coverage=min(v["landcover_coverage"] for v in result.values()),
        minimum_ghsl_built_coverage=min(v["ghsl_built_coverage"] for v in result.values()),
        unknown_class_cells=[gid for gid, value in result.items() if value["unknown_class_fraction"] > 0],
        ghsl_source_reference="https://human-settlement.emergency.copernicus.eu/ghs_buS2023.php")


def _examples(cells, population, observations, categories, output):
    by_id = {c["global_id"]: c for c in cells}
    settlements = {p["geoname_id"]: p for p in population["settlements"]}
    names = collections.defaultdict(list)
    for place in population["settlements"]:
        names[place["global_id"]].append(place)
    choices = []
    for pid, criterion in ((3173435, "city centre: exact GeoNames Milan point cell"),
                           (3165524, "isolated dense centre: exact GeoNames Turin point cell; city terrain still requires a connected dense component"),
                           (3176219, "coastal city: exact GeoNames Genoa point cell"),
                           (3167022, "water-dominated coast: exact GeoNames Savona point cell")):
        if pid in settlements:
            choices.append((settlements[pid]["global_id"], criterion))
    milan = settlements.get(3173435)
    if milan:
        anchor = by_id[milan["global_id"]]
        aq, ar = anchor["col"] - anchor["row"] // 2, anchor["row"]
        candidates = []
        for c in cells:
            q, r = c["col"] - c["row"] // 2, c["row"]
            distance = max(abs(q-aq), abs(r-ar), abs(q-aq+r-ar))
            if 2 <= distance <= 4 and .20 <= c["built_fraction"] < .40 and c["water_fraction"] < .05:
                candidates.append((abs(c["built_fraction"] - .27), distance, c["global_id"]))
        if candidates:
            choices.append((min(candidates)[2], "urban fringe example: 2..4 neighbour steps from Milan anchor, 20..<40% whole-hex Built, <5% water; closest to 27%; not a municipal claim"))
    rural = [c for c in cells if c["built_fraction"] < .01 and c["water_fraction"] < .01]
    if rural:
        c = min(rural, key=lambda c: (-c["cropland_fraction"], c["global_id"]))
        choices.append((c["global_id"], "rural example: maximum cropland among cells with <1% Built and <1% water; stable ID tie"))
    sidecar = output / "candidate-places.json"
    if sidecar.exists():
        places = json.loads(sidecar.read_text(encoding="utf-8"))
        lakes = {gid: p["name"] for p in places["lakes"] for gid in p["member_global_ids"]}
        shore = [by_id[gid] for gid in lakes if .1 <= by_id[gid]["water_fraction"] < .6
                 and by_id[gid]["built_fraction"] > .01]
        if shore:
            c = min(shore, key=lambda c: (abs(c["built_fraction"] - .24), c["global_id"]))
            choices.append((c["global_id"], f'lakeside example: actual named portion of {lakes[c["global_id"]]}, 10..<60% water, closest Built to24%'))
    records = []
    for gid, criterion in choices:
        labels = sorted(names[gid], key=lambda p: (-p["source_population_for_label_rank"], p["geoname_id"]))
        records.append(dict(observations[gid], selection_criterion=criterion,
            representative_settlement=labels[0]["name"] if labels else None,
            settlement_ids=[p["geoname_id"] for p in labels],
            classifications={key: value[gid] for key, value in categories.items()}))
    return records


def build_comparison(cells, grid, population, base_rules, output, budget, source_metadata=None):
    budget.check()
    observations, audit = audit_observations(cells)
    audit["built_metadata_verification"] = source_metadata
    categories, summaries = {}, []
    for key, label, denominator, town, city in VARIANTS:
        rules = deepcopy(base_rules)
        if denominator is None:
            rules["version"] = 1
            rules["urban"] = dict(town_nonwater=town, city_nonwater=city, city_min_component=2)
        else:
            rules["version"] = 2
            rules["urban"] = dict(policy_version=1, metric="combined-built-proxy-v1", denominator=denominator,
                town_threshold=town, city_threshold=city, city_min_component=2, missing_coverage="reject")
        classified = deepcopy(cells)
        classify(classified, rules)
        categories[key] = {c["global_id"]: _category(c) for c in classified}
        groups = {kind: sorted(c["global_id"] for c in classified if _category(c) == kind)
                  for kind in ("city", "town", "natural", "water", "snow")}
        original = categories[VARIANTS[0][0]]
        changes = [dict(global_id=gid, before=original[gid], after=kind)
                   for gid, kind in sorted(categories[key].items()) if original[gid] != kind]
        dense_candidates = [c["global_id"] for c in classified if not c["special_surface_id"]
            and (c["built_fraction"] if denominator == "whole_hex" else
                 c["built_fraction"] / (1-c["water_fraction"]) if c["water_fraction"] < 1 else 0) >= city]
        summaries.append(dict(id=key, label=label, rules=rules,
            counts={kind: len(ids) for kind, ids in groups.items()}, global_ids=groups,
            urban_cells=len(groups["city"])+len(groups["town"]), changed_from_existing=changes,
            dense_threshold_candidate_ids=sorted(dense_candidates),
            dense_candidates_below_component_minimum=sorted(set(dense_candidates)-set(groups["city"])),
            hidden_urban_metadata_on_special=[c["global_id"] for c in classified if c["urban_id"] and c["special_surface_id"]]))
    report = dict(schema_version=1, version=VERSION, cells=len(cells),
        unchanged="All policies consume the same frozen source fractions, elevations, waters, grid and population. Only urban policy differs; every variant retains dense-component minimum2 and existing special precedence.",
        source_audit=audit, policies=summaries,
        representative_cells=_examples(cells, population, observations, categories, output))
    filename = "urban-policy-comparison"
    budget.write(output/(filename+".json"), json.dumps(report, sort_keys=True, ensure_ascii=False, indent=2, allow_nan=False).encode())
    rows = ["# Urban policy comparison", "", report["unchanged"], "", "## What Built means", "", audit["formula"], "", audit["hybrid_semantics"], "", audit["ui_value"], "", audit["missing_data"], "", "## Same observations, explicit denominator", "",
        "| Policy | Town | City | Total urban | Changed cells |", "|---|---:|---:|---:|---:|"]
    rows += [f'| {p["label"]} | {p["counts"]["town"]} | {p["counts"]["city"]} | {p["urban_cells"]} | {len(p["changed_from_existing"])} |' for p in summaries]
    rows += ["", "The first two rows isolate the denominator change at the old numerical thresholds. Whole-hex 40/60 and non-water 40/60 isolate the denominator at the proposed thresholds. Water/snow cells remain separate from visible urban counts.", "", "## Representative source observations", "",
        "| ID / example | ESA urban raw | ESA after water | GHSL built | Combined whole hex | Combined non-water | Water |", "|---|---:|---:|---:|---:|---:|---:|"]
    for e in report["representative_cells"]:
        values = [e[k]*100 if e[k] is not None else None for k in ("esa_urban_class_fraction", "esa_urban_after_water_adjustment", "ghsl_built_whole_hex_fraction", "combined_built_whole_hex_fraction", "combined_built_nonwater_fraction", "water_fraction")]
        rows.append(f'| {e["global_id"]} / {e["representative_settlement"] or "no settlement point"} | ' + " | ".join(f"{v:.3f}%" if v is not None else "unavailable" for v in values) + " |")
    rows += ["", "Selection criteria, all classifications, exact fractions, coverage and every changed hex ID are in the JSON report. Population and named-place membership are not recalculated by this comparison.", ""]
    budget.write(output/(filename+".md"), "\n".join(rows).encode())
    _preview(cells, grid, summaries, categories, output/(filename+".svg"), budget)
    return report, [filename+extension for extension in (".json", ".md", ".svg")]


def _preview(cells, grid, summaries, categories, path, budget):
    polygons = {c["global_id"]: projected_polygon(c, grid) for c in cells}
    bounds = shapely.union_all(list(polygons.values())).bounds
    scale = min(475/(bounds[2]-bounds[0]), 430/(bounds[3]-bounds[1]))
    palette = dict(natural="#e3e1d3", town="#e9a05e", city="#b83c59", water="#759fbd", snow="#fdfcfa")
    parts = ['<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="1080" viewBox="0 0 1600 1080">',
        '<rect width="1600" height="1080" fill="#f8f6ee"/>',
        '<text x="24" y="30" font-family="sans-serif" font-size="24">Northern Italy — urban thresholds and denominator comparison</text>',
        f'<text x="24" y="53" font-family="sans-serif" font-size="14">Same {len(cells):,} observed hexes; no new source aggregation. Orange: town · red: city · blue: water · grey: natural terrain.</text>']
    for index, summary in enumerate(summaries):
        ox, oy = 24+(index % 3)*530, 80+(index // 3)*487
        label = html.escape(summary["label"])
        counts = summary["counts"]
        parts.append(f'<text x="{ox}" y="{oy}" font-family="sans-serif" font-size="19" font-weight="600">{label}</text>')
        parts.append(f'<text x="{ox}" y="{oy+21}" font-family="sans-serif" font-size="13">{counts["town"]} town + {counts["city"]} city = {summary["urban_cells"]} urban cells</text>')
        for gid, polygon in polygons.items():
            points = " ".join(f'{ox+(x-bounds[0])*scale:.2f},{oy+32+(bounds[3]-y)*scale:.2f}' for x,y in polygon.exterior.coords)
            fill = palette[categories[summary["id"]][gid]]
            parts.append(f'<polygon points="{points}" fill="{fill}" stroke="#a8a499" stroke-width=".16"/>')
    parts.append('<text x="24" y="1063" font-family="sans-serif" font-size="13">Whole-hex Built is a combined urban-envelope proxy, not measured building footprint. Names and population do not determine these classes.</text></svg>')
    budget.write(path, "\n".join(parts).encode())
