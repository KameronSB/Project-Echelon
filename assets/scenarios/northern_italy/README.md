# Northern Italy V2 runtime assets

These six files are byte-for-byte copies from the supplied
`E:/NorthernItaly/generated/northern_italy_v2/`. They replace the previous V1
Northern Italy terrain while retaining the same 2,230 microhex footprint.
Runtime uses project-relative paths and never reads the absolute provenance
paths in the metadata or launches the GIS compiler.

The actual writer and classification contract were inspected in
`E:/NorthernItaly/map_v2/binary.py`, `grid.py`, `build.py` and `terrain.py`.
`ECHMAP02` uses a 264-byte header, 168-byte micro records, 32-byte macro records,
and an explicit local-index membership table. Global IDs remain sparse keys.
The 16 radius-eight macro parents have 23..217 active children; four are complete.
The supplied macro GeoJSON is the exact union boundary of each parent's active
children, including partial crop parents. It is no longer V1's regular coarse grid.

## Runtime macro overview

The zoom-based unit overview reads the loaded V2
`cells[coordinate].macro_id` and actual map members for its counts, bounds and
badge anchors. It must not substitute the synthetic 61-cell partition or the
legacy 165-parent description nested in inherited metadata. No asset or checksum
changes are needed for overview display; do not regenerate this package for UI
work.

The view button cycles `Auto -> Macro -> Micro -> Auto`. Auto uses actual
projected microhex size with separate 22/28-UI-pixel enter/exit thresholds.
Faction-separated, bounded summaries show combat Battalions, separate physical
HQs and current effective formation presence. `6/9` includes reserves and means
six local on-map Battalions out of nine known current on-map members, not combat
strength or readiness. HQs and off-map/removed units are excluded from fractions;
hidden factions and unknown totals are not inferred.

Hover/click opens a paged local breakdown. Formation selection retains global
command membership; centring and zooming are explicit. Terrain-only display
removes faction tint without changing ownership, terrain classes, legend or
macro geometry. Existing very dark sea-level terrain can become visible when
tint is removed. See the [overview report and captures](../../../docs/zoom-macro-unit-overview-v1.md).

## Terrain provenance and validation

Hybrid terrain components and continuous eight-channel cover fractions are
preserved alongside the original elevations, quantized channels, infrastructure
summaries and settlement uncertainty. `terrain_catalogue.json` names the stored
components; `terrain_rules_used.json` records the source classification thresholds.
The source's landform heuristic uses relief OR elevation (Mountains: 500 m relief
or 1,200 m mean; Hills: 180 m relief or 450 m mean). No actual V2 mountain cell
qualifies on altitude alone. These are heuristic labels, not historical surveys.

The V2 package contains inherited per-cell river presence classes, not fitted
river geometry. Any separately packaged `rivers.json` is an optional display
layer with its own validated grid identity and provenance; it does not enable
crossing restrictions, measured widths or connected road/rail networks.

Source credits: ESA WorldCover 2021; Copernicus DSM at native resolution from the
listed COG tiles; OpenStreetMap contributors via the original Geofabrik extracts.
The original metadata, modern-source warning, limitations and source signatures
are preserved intact. Raster signatures marked `fast` are sampled hashes, not
full cryptographic source checksums. This is experimental modern-source terrain,
not a verified 1935 landscape. WorldCover class mixtures remain source heuristics.

Only necessary runtime data is packaged. CSV, micro GeoJSON and build reports
remain read-only audit inputs in the source directory. The standard-library
validator checks all binary/CSV/GeoJSON attributes, micro vertices, reciprocal
adjacency, macro member boundaries, hybrid classification and all nine supplied
`build_complete.json` checksums without GIS libraries or regeneration:

```powershell
python tools/validate_northern_italy.py E:\NorthernItaly\generated\northern_italy_v2 --runtime assets/scenarios/northern_italy
```

Packaged SHA-256 checksums:

| Asset | SHA-256 |
| --- | --- |
| `northern_italy.echmap` | `7809aa2e5873bd0432475b4add175408d37adeec7efeeefd61242aace0883f12` |
| `northern_italy_metadata.json` | `c03409f2f1e98d3131b3ac3b49e1a56a9376b713b8664ff7bb20b1778f6b29eb` |
| `northern_italy_macrohexes.geojson` | `a435c9eef69c2d7012b20feae2d2f3b556739cd3c9e177f4b09b307ddec59799` |
| `macro_membership.json` | `62bcb056cea634714169f8bfbb2d2d31c97949b67d43b2786b4c9abe3d7de78f` |
| `terrain_catalogue.json` | `f9bfa2adaa653e398c7069fc3c54f7ae374b8cf59f47d0250b2ae815bc261cc8` |
| `terrain_rules_used.json` | `a0319f8ecd48ce0b2f86393a9923a9784affd8ca81e9510a99909083db13fe99` |
