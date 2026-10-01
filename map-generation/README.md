# Project Echelon — Map generation

**Downloader: 1.1.1 (unchanged) · Source inspector: 0.1.0 · Documentation iteration: 8 · Updated: 1 October 2026**

Build one shared offline-data pipeline for Northern Italy, Europe and the world.
Keep source downloads and processing workspace inside this repository, with
explicit disk budgets. Preserve the game's existing grid, terrain catalogue and
export contracts when the processing stages are implemented.

This README belongs at `Project-Echelon/map-generation/README.md`, alongside
`download_raw_data.py` — not in the Rust repository root. The working folder in
the supplied screenshot is named `map-generation`; do not create a second
`mapgen` folder just for this update.

## Current status: Northern Italy V3 policy preview

Iteration 8 fixes geographic registration in the shared Rust presentation and
adds interior lake label points in place processor **0.2.0**. The independent
source audit proved that the frozen city records and containing cells were
correct. The Bevy ground-plane embedding reversed east–west; the camera itself
was a normal north-up view. The corrected conversion, inverse picking and exact
frontline corners now share one transform. A second defect put Como, Orta and
Varese's lake cell centres outside their water polygons; eight lake records now
retain explicit interior points, with their existing cell IDs and memberships.

The default V3 output has been rebuilt from cached inputs and reloaded. Terrain,
population, rivers, policy and loaded grid/macro membership are byte-identical.
The previous generation is preserved as `output/northern-italy-v3-before-registration`.
See the [registration report](../docs/northern-italy-v3-registration.md) for the
proven causes, exact hashes, complete coordinate audits, before/after captures,
changed-file list, executed commands and limits. No source fetch or dependency
change was needed.

```powershell
cargo run -p ech_app -- --scenario=italy-v3
# Bounded native evidence; normal layout, fixed anchors, top-down and rotated views:
$env:ECH_GEOGRAPHIC_CAPTURE = 'after'
cargo run -p ech_app -- --scenario=italy-v3
Remove-Item Env:ECH_GEOGRAPHIC_CAPTURE
.\.venv\Scripts\python.exe map-generation/render_geographic_captures.py
.\.venv\Scripts\python.exe map-generation/audit_v3_geographic_places.py --runtime-directory map-generation/output/northern-italy-v3/registration/after --compare-before map-generation/reports/v3-geographic-labels/source-audit-before.json
```

The `before` diagnostic value names an output directory; it does not restore
the old transform or old data. Preserved before captures contain the actual
pre-repair run. Rebuilding uses `reclassify --variant v3` below, which preserves
different existing output and reports its staged replacement for review.

Iteration 7 adds candidate compiler **0.2.0**, a separate **Northern Italy V3**
main-menu entry, configurable urban classification, major-city identities and
named inland lake portions. Its initial **experimental** preset is 40% town /
60% city of the whole-hex **combined built proxy**. It has not been promoted to
a general terrain rule. Original, checked-in V2, and the first candidate remain
separate. See the [V3 guide](../docs/northern-italy-v3.md) for the full metric audit,
policy comparison, named-place method, population limits and larger-map assessment.

Policy: `northern-italy/urban-policy-preview.json`; regional configuration:
`northern-italy/v3.json`. The latter pins the reviewed first candidate's canonical
hash. Reclassification reuses its exact measured fractions, elevations, population
and canonical rivers. Lake observations have a separate identity-checked cache;
threshold edits recompute only dependent classification, city membership,
exports and previews. No packages, source downloads or runtime GIS were added.

```powershell
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preflight --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py reclassify --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py compare --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py validate --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preview --variant v3
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3
cargo run -p ech_app
# Choose Northern Italy V3, or launch it directly:
cargo run -p ech_app -- --scenario=italy-v3
```

For a different policy, use `--urban-policy <repository-local-json>` with
`reclassify --variant v3 --output map-generation/output/<new-name>`. Open the
completed preview with
`cargo run -p ech_app -- --scenario=italy-v3 --v3-preview=map-generation/output/<new-name>`.
Existing sessions retain their loaded terrain and policy. There is no file
watcher or paused-session mutation. Different outputs never replace working
maps automatically. All generated outputs, old copies and caches still share
the 2 GB cap and 22 GB free-space floor.

### Built metric audit and preview comparison

The old `Built` readout is whole-hex `B`, while the old classifier used
`B/(1-W)` for GSHHG water fraction `W`. It is **not** literal GHS building
coverage. Source conversion is
`B = min(1-W, max(ESA_urban*(1-W)/ESA_nonwater, GHS_built_m2/whole_hex_area))`.
ESA urban-class area and GHS built-surface area have different meanings; their
maximum is the existing candidate-only urban-envelope proxy. V3 preserves
that conversion and labels it explicitly. Milan's anchor has 90.86% proxy but
32.66% GHS footprint coverage. All 2,230 stored proxy values reproduced exactly.
Urban-source coverage is complete within polygon round-off in this footprint;
V3 rejects incomplete/unknown coverage instead of filling or renormalising it.

| Same cached observations | Town | City | Total urban |
|---|---:|---:|---:|
| Current 10/35 non-water | 289 | 80 | 369 |
| 10/35 whole hex | 288 | 76 | 364 |
| 35/55 whole hex | 61 | 25 | 86 |
| **40/60 whole hex — experimental preview** | **45** | **24** | **69** |
| 50/70 whole hex | 26 | 14 | 40 |
| 40/60 non-water | 46 | 24 | 70 |

Thus thresholds explain most of the change; denominator changes alone remove
five urban cells at 10/35 or one at 40/60. Generated
`urban-policy-comparison.json/.md/.svg` records all changed IDs, exact formulas,
independent source metrics, coverage, same-denominator comparisons and centre,
fringe, rural, coastal and named-lakeside examples. `urban-observations.json`
retains both denominators and source quantities. Undefined non-water fractions
are null. The effective versioned policy and its SHA-256 are in metadata and
canonical content identity. Python recomputes the policy hash; Rust validates
the policy and exact metadata/rules equality, without a new hash dependency.

V3 has 25 major-city labels, 65 associated urban hexes, eight named lakes and
68 cells with measured named-lake portions. Settlement identity is independent
of terrain density: a city point may sit in a town/rural/water-classified cell.
Connected urban association is bounded and competes between distinct city
anchors; it is not a municipality boundary and creates no town rings. Lake
names are explicit sourced overrides on GSHHG IDs, with interior-point checks
and island exclusions; smaller unnamed lakes remain reported. Selected
associations have client-local outlines, and labels are decluttered against UI.

Native Windows Cargo is used for iteration 7. The earlier AVG quarantine and
WSL verification notes below describe iteration 6, not a requirement to use WSL.

## Preserved first-candidate evidence (iteration 6)

Iteration 6 adds an offline Python candidate compiler **0.1.0**, terrain adapter
**0.1.0** and river fitter **1.0.0**, with opt-in Rust loading. Downloader **1.1.1**
and inspector **0.1.0** remain unchanged. The previously empty `ech_mapgen/`,
`northern-italy/` and `tests/` directories now contain implementation, configuration
and deterministic fixtures. The earlier downloader/inspector test files described
in this guide were absent from this checkout; their historical counts are not
current test results.

The candidate uses **all 2,230 existing V2 cells and their 16 stored parents**.
There are four complete 217-child parents and twelve clipped parents containing
23 to 175 children. No synthetic radius-four partition is used. Source IDs, exact
integer corners, neighbour ordering and membership remain unchanged. The source
side is **2,999.952005118635 projected metres**, inherited from the fixed global
lattice, not 3 km centre spacing. True ground scale varies with latitude in this
projection; this milestone does not resize it. Old V1 metadata mentioning 165
parents is historical and excluded from candidate metadata.

The live offline downloader verification passed **76 files**, **4,001,978,662
bytes**, before candidate processing. The working interpreter remains the root
`.venv` Python 3.10.7, NumPy 2.2.6, Rasterio 1.4.4, Fiona 1.10.1, Shapely 2.1.2
and PyProj 3.7.1. No packages were installed or upgraded. Shapely and PyProj were
already installed and are used for polygon intersections and CRS transforms.
No GIS source download, catalogue refresh or archive-wide extraction occurs.

### GMTED warnings resolved by variable selection

The local NetCDF products are opened explicitly as `surface_altitude`,
`surface_altitude_minimum` and `surface_altitude_maximum`. All three supplied
EPSG:4326 transforms, including their small origin offset, remain intact. They
have 86,400 by 33,600 pixels, metre units, scale 1, offset 0, NoData -32768 and
EGM96 vertical metadata. Coverage is approximately 56 S to 84 N, not polar coverage.
`lat_bnds` and `lon_bnds` are verified two-column CF coordinate-bound arrays;
all six are retained as auxiliary observations without assigning them a CRS.
The unchanged inspector still emits its original six warnings; the candidate
report supplies the resolved interpretation and real sample evidence.

Both 45 N ESA tiles are used with seam/overlap checks. Small smoke builds preceded
full runs. Two independent full terrain runs agreed exactly; valid negative
minimum elevations occur in 28 cells (minimum -16 m). No source min/mean/max
ordering violations were found. Modern population is **2020, unscaled**;
reviewed historical targets were not supplied. Further Europe/world generation
remains outside this implementation.

See **Candidate commands and contracts** below for runnable operations, storage,
source conversions, reports and verification limits. Original and checked-in V2
assets remain separate, unchanged defaults. This guide's older installation and
acquisition instructions are retained as historical/reference instructions, not
steps to repeat on the working checkout.

## Inspection installation reference — already run in the supplied log

Merge this package's `map-generation` contents into your existing folder.
Add `inspect_raw_data.py`, `requirements-inspect.txt` and the new test file.
Merge/replace this README after preserving useful local notes. Keep the existing
`download_raw_data.py` at version 1.1.1; it is not included in this update.
Do not delete `ech_mapgen`, regional configuration, earlier tests, or raw data.
Earlier downloader test/results files mentioned in the inventory remain part of
the previous releases; they are not duplicated in this inspection-only ZIP.

### First, verify the completed acquisition

From your current activated environment:

```powershell
Set-Location "E:\Project-Echelon"
python .\map-generation\download_raw_data.py verify
python .\map-generation\download_raw_data.py status
```

For the unchanged store in the successful log, expect **76 cached files** to pass.
These commands are offline. A fresh `fetch` is unnecessary. Keep archives packed.
The status free-space figure is live; the earlier projected figure is not a
measurement of the disk after other software has run.

### Install the inspection environment

The latest run already opened all source metadata using the repository-root
`.venv`. Continue using that working interpreter; do not create or reinstall a
second environment just because both setup routes are documented below. The
following instructions remain a reference for a fresh machine.


Acquisition used the standard library only. Opening geographic formats now
needs NumPy, Rasterio and Fiona. Use a separate repository-local environment so
these packages do not change the already-working project environment.
Run `python -m venv` only when `map-generation/.venv` does not already exist.
The exact installed versions are reported by the inspector.

```powershell
Set-Location "E:\Project-Echelon"
python -m venv .\map-generation\.venv
.\map-generation\.venv\Scripts\python.exe -m pip install --only-binary=:all: --no-cache-dir -r .\map-generation\requirements-inspect.txt
.\map-generation\.venv\Scripts\python.exe .\map-generation\inspect_raw_data.py --doctor
```

The install downloads **Python packages**, not the four-gigabyte GIS collection.
`--only-binary=:all:` avoids attempting a local native-library build. Stop and
report an installation/driver error rather than redownloading map sources or
removing checks. Rasterio wheels can differ in included optional GDAL drivers;
`--doctor` checks `GTiff`, `netCDF`, and Fiona's Shapefile read support. It reports
issues without reading raw data or creating an inspection report.

For strict repository-only installation scratch as well, set this PowerShell
session's temporary directory around the pip command (restore it afterwards):

```powershell
$oldTemp = $env:TEMP
$oldTmp = $env:TMP
New-Item -ItemType Directory -Force .\map-generation\data\temp\python-setup | Out-Null
$env:TEMP = (Resolve-Path .\map-generation\data\temp\python-setup).Path
$env:TMP = $env:TEMP
try {
    .\map-generation\.venv\Scripts\python.exe -m pip install --only-binary=:all: --no-cache-dir -r .\map-generation\requirements-inspect.txt
} finally {
    $env:TEMP = $oldTemp
    $env:TMP = $oldTmp
}
```

The environment lives under the repository. The shorter pip command above may
use the system temporary folder during installation; the guarded variant keeps
that scratch local too. Do not run both just for the sake of it. Installation
size is not part of the 4.002 GB data payload and has not been measured on Windows.

### Inspect the downloaded source files

```powershell
.\map-generation\.venv\Scripts\python.exe .\map-generation\inspect_raw_data.py
```

This reads the downloader's manifest, receipts recorded in it, store marker and
location pointer. It checks that recorded files still exist with the recorded
length; opens GeoTIFFs, NetCDF rasters and Shapefiles in local archives; reports
CRS, source-coordinate bounds, dimensions/resolution, NoData, band metadata,
vector field names and feature counts; and checks the format of the first
GeoNames settlement row. It inspects all recognized GIS layers inside the ZIPs,
not merely the first layer. It does not extract archives or enumerate every
vector feature. No HTTP catalogue or source requests are made.

Outputs, which are **reports rather than playable maps**:

```text
map-generation/reports/raw-data-inspection.json
map-generation/reports/raw-data-inspection.md
```

For an additional small raster-read smoke test:

```powershell
.\map-generation\.venv\Scripts\python.exe .\map-generation\inspect_raw_data.py --sample-rasters
```

The optional test requests only a central window up to 16 x 16 pixels per raster,
not a full raster array. It is not representative terrain/population sampling.
Compressed blocks and ZIP seeking can entail additional internal reads and
buffering, so neither instant completion nor a fixed tiny RAM footprint is
promised. Full-grid byte estimates in the JSON are calculated only; no whole-grid
arrays are allocated. They are not estimates of required RAM for later windowed
processing, and should not be added to disk usage as though those arrays exist.

### Reading the result

| Result | Meaning |
|---|---|
| `METADATA_CHECKS_PASSED` | No issues found by this inspection; not proof of geographic correctness or map compatibility. |
| `COMPLETED_WITH_WARNINGS` | Metadata opened, but issues such as unrecognized CRS or incomplete selection metadata need review. |
| `ISSUES_FOUND` | One or more source/metadata checks failed; JSON/Markdown contain per-file details. Do not generate a map yet. |
| `ENVIRONMENT ISSUE` | A Python package or required format driver is unavailable. No source report is generated. |

Exit 0 means the command completed without inspection errors (warnings may still
exist); 2 means blocked/failed; 130 means interrupted. Reports are written via
small temporary files inside `reports` and replace only the inspector's previous
reports. No resume checkpoint is needed; an interrupted metadata scan can be
rerun. Pre-existing temporary reports are not deleted automatically.

The inspector **does not rehash four gigabytes**; run `download_raw_data.py verify`
for that. It also does not check every raster pixel, all ZIP CRCs, geometry
validity, river-network continuity, every settlement row, historical targets, or
the game's grid. A raster bounding box is not proof that all cells within it have
valid data. Missing CRS is reported, not silently replaced with EPSG:4326. No
population totals are computed or historical multipliers applied here.

### Inspection storage and source preservation

All reports are repository-local; raw source files remain unchanged. The default
free-space floor is **22 decimal GB**, including headroom, consistent with the
downloader. Each report is capped at 10 MiB with preflight write headroom. There
is no alternate-drive or network fallback. GDAL writable auxiliary metadata is
disabled and PROJ network access is disabled. Symlinks/junctions escaping the repo,
or a `reports` alias overlapping `data/raw`, are rejected.

The generated `.venv`, report files and temporary setup directory should remain
untracked; merge `gitignore-inspection-additions.txt` into the root `.gitignore`.
Do not replace the existing ignore rules.

## Downloader commands (retained reference)

The successful acquisition is already complete. The commands below remain
reference documentation, not an instruction to download the same files again.

The downloader requires **Python 3.10+** and uses only the standard library. The
Python 3.10.7 shown in the screenshot can run it; no GIS package installation is
needed for acquisition. These commands use `python` to respect an activated
virtual environment. The Windows `py` launcher can also run the script.

```powershell
Set-Location "E:\Project-Echelon"
python --version
python .\map-generation\download_raw_data.py --version
python .\map-generation\download_raw_data.py status
python .\map-generation\download_raw_data.py plan
```

Expected script version: `Echelon raw downloader 1.1.1`.

After reviewing a complete plan marked `READY`, and the source conditions:

```powershell
python .\map-generation\download_raw_data.py fetch
```

Enter `DOWNLOAD` at the confirmation prompt. After acquisition:

```powershell
python .\map-generation\download_raw_data.py verify
```

`fetch` makes a fresh plan before requesting confirmation, so changes in
availability, size or disk space are not ignored. Running the script without a
command is equivalent to `plan`, never `fetch`.

## Commands and outputs

| Command | Network activity | What it does |
|---|---|---|
| `--version` | None | Prints the installed downloader release. |
| `status` | None | Reports the local store, recorded-file count and actual free space. Does not validate file hashes. |
| `plan` | Small catalogue responses and HEAD/range-size probes | Discovers all selected files and measures their sizes without reading bulk dataset bodies. Saves the plan. |
| `fetch` | Catalogue/probe requests plus explicitly approved file transfers | Downloads one file at a time, preserves resumable partials, hashes completed files, and records receipts. |
| `verify` | None | Checks already-recorded file lengths, signatures and hashes. Reports ZIP member sizes without extraction. |

The default plan file is:

```text
map-generation/raw-data-plan.local.json
```

It includes source URLs, attribution, exact byte counts, unknown-source errors,
additional bytes after cache reuse, free space, storage limits and a `ready`
boolean. A known subtotal is **not** labelled a complete total when sizes are
missing. When source probing finishes but a budget or source fails, the blocked
report is still saved. Discovery failures before a file list exists stop earlier
and print the offending item/value; they cannot produce a complete size plan.

Metadata and file probes still use some network traffic. Catalogue-body reads are
bounded separately; `plan` is not an offline command. Request overhead is not a
full accounting of ISP-billed traffic. Exit codes are 0 for successful operations
(or a cancelled confirmation), 2 for a blocked/failed operation, and 130 for Ctrl+C.

## Repository-only storage

The downloader locates the checkout from its own path and an ancestor
`Cargo.toml`, rather than hard-coding E: or F:. An explicit `--repo` overrides
that detection:

```powershell
python .\map-generation\download_raw_data.py plan --repo "E:\Project-Echelon"
```

All newly downloaded data, partial files, receipts and source manifests go to:

```text
<repository>/map-generation/data/raw/
```

There is **no F: setting, external-store mode or automatic fallback**. A
junction/symlink or mounted subdirectory that escapes the checkout or uses a
different volume is refused. `--storage repo` remains optional; the old
`--storage auto` spelling is accepted for compatibility but now also means
repository-only. `--storage external` and `--external-root` are removed.

| Default guardrail | Value | Meaning |
|---|---:|---|
| Total raw-store cap | 10 GB | Includes existing files and additional payload, plus a small metadata allowance. Not a predicted dataset size. |
| Additional payload per invocation | 10 GB | Includes retry payload, not only successfully installed files. A safety ceiling, not a target to fill. |
| Protected drive free space | 20 GB | Space the downloader must leave unused. |
| Additional headroom | 2 GB | Buffer above that reserve. |
| Effective minimum free space | 22 GB | Checked before acquisition and periodically while writing. |

All these quantities are decimal GB; reports also show GiB. For example, with
50 GB actually free, a hypothetical 6 GB acquisition leaves approximately 44 GB,
before other programs write to the drive. You do not need to free 80–100 GB
merely because that much space might become available.

The script does not extract archives, call `pip`, build Rust, or write bulk
scratch data to a system temporary folder. Partials are streamed directly beside
their intended destinations. It does not reserve operating-system disk quotas:
other applications can consume free space between checks, so avoid filling the
SSD with unrelated work during acquisition.

### Download size is not processing size

The successful full plan supplied from the user's PC on 29 September 2026
measured **76 files totalling 4.002 GB (3.727 GiB)**. These are download-file
bytes, not extracted data or map-generation workspace. The run reported
102.422 GB free and projected 98.420 GB remaining after the payload.

| Group | Observed download-file size, rounded GB |
|---|---:|
| Elevation | 2.366 |
| Land cover, including processed-area masks | 0.449 |
| Rivers | 0.544 |
| Shorelines/lakes | 0.149 |
| Population | 0.322 |
| Built-up surface | 0.153 |
| Settlements | 0.014 |
| Countries | 0.005 |
| **Total** | **4.002** |

The later user-supplied `fetch` log confirms that this **same 4.002 GB payload
completed downloading**. The values are observed results, not hard-coded expected
sizes. A future `plan` measures any deliberately changed selection; an offline
`status` reports the actual current store and free space. Some
sources are rolling downloads. The 10 GB caps remain limits, not targets.

There are three separate storage needs:

1. Source files as downloaded, including packed ZIPs and compressed rasters.
2. Extracted datasets that may coexist with the original archives.
3. Map-generation intermediates, final maps, the Rust build cache and other work.

`verify` reports summed ZIP member sizes after download, but this is not a full
GIS workspace estimate. NetCDF/TIFF data may expand further in memory or when
converted. World-scale processing and output have **not** been benchmarked for
this SSD. Do not extract every archive or create a second global raster copy by
default.

Future processing scripts must use repository-local windowed/chunked processing,
preflight their peak workspace, preserve the free-space floor, and stop if the
repository drive cannot accommodate the job. The former 60 GB workspace target
and F: fallback are not an instruction to allocate that space here.

### Explicitly changing a limit

Change caps only after inspecting the reported total; do not reduce the reserve
just to make an unexpected download fit. For example, this deliberately changes
both acquisition caps to 12 GB while keeping the 22 GB free-space policy:

```powershell
python .\map-generation\download_raw_data.py plan --max-download-gb 12 --repo-max-gb 12
python .\map-generation\download_raw_data.py fetch --max-download-gb 12 --repo-max-gb 12
```

Use the same options for planning and downloading. These flags permit larger
transfers; they do not improve source resolution or automatically select more
layers. The data selection is unchanged by this release.

## Shared data layout

```text
map-generation/
    README.md
    download_raw_data.py
    inspect_raw_data.py
    requirements-inspect.txt
    .venv/                             # Optional dedicated GIS environment
    reports/                           # Inspector output, not raw copies
        raw-data-inspection.json
        raw-data-inspection.md
    tests/
        test_raw_downloader.py
        test_source_inspector.py
    ech_mapgen/                         # Existing project code; preserved
    northern-italy/                     # Existing regional configuration
    europe/
    world/
    raw-data-plan.local.json            # Generated size report
    raw-data-location.local.json        # Local store pointer after first fetch
    data/
        raw/                           # Implemented downloader output
            elevation/
            landcover/
            rivers/
            shorelines/
            population/
            builtup/
            settlements/
            countries/
            .echelon-store.json
            manifest.json
            landcover-catalogue.json
        processed/                     # Planned; not generated by downloader
        cache/                         # Planned; not generated by downloader
        temp/                          # Planned; not generated by downloader
    output/                            # Planned map candidates, not raw copies
```

One raw store supplies all three map extents. Later processing selects/crops the
required region instead of downloading identical source files again. The source
selection is worldwide by default; this is **not** three separate acquisitions.

The physical source grid is separate from the game's microhex/macrohex grid.
Changing a source profile must not silently resize hexes, renumber tiles, alter
macro membership or change an established geographic origin.

## Selected sources and references

The script's source inventory is authoritative for exact URLs. The plan records
those URLs and all probed sizes. Source access or terms can change; retain the
provided notices and review them before redistribution.

| Layer | Selection | Reference and caveat |
|---|---|---|
| Elevation/relief | GMTED2010 mean, minimum, maximum at 15 arcseconds | [Fixed Zenodo conversion deposit](https://zenodo.org/records/14537811). Three **format-converted NetCDF** files, not the original USGS ArcGrid archives. Publisher's rounded sizes total about 2.37 GB. Original GMTED2010 is described by [USGS](https://www.usgs.gov/centers/eros/science/usgs-eros-archive-digital-elevation-global-multi-resolution-terrain-elevation). Missing/polar coverage requires later inspection. |
| Land cover | ESA CCI/C3S 2020, product 2.1.1, 300 m; `lccs_class` and `processed_flag` | [Microsoft Planetary Computer COG collection](https://planetarycomputer.microsoft.com/api/stac/v1/collections/esa-cci-lc), [original CDS product](https://cds.climate.copernicus.eu/datasets/satellite-land-cover). Every paginated tile in the selected year is discovered. Total bytes are measured, not hard-coded. Not WorldCover 10 m or satellite-image composites. |
| Rivers | HydroRIVERS v1, global shapefile archive | [HydroRIVERS](https://www.hydrosheds.org/products/hydrorivers). Network geometry, not measured bridge data or guaranteed river widths. |
| Shorelines/lakes | GSHHG 2.3.7 shapefile archive | [GSHHG](https://www.soest.hawaii.edu/pwessel/gshhg/). Preserve supplied notices and distinguish the hierarchy of coast, lake and island polygons during processing. |
| Population | GHS-POP 2020, R2023A, 1 km Mollweide | [JRC download directory](https://jeodpp.jrc.ec.europa.eu/ftp/jrc-opendata/GHSL/GHS_POP_GLOBE_R2023A/GHS_POP_E2020_GLOBE_R2023A_54009_1000/V1-0/). Modern population distribution; no historical scaling is performed by the downloader. |
| Built-up area | GHS-BUILT-S 2020, R2023A, 1 km Mollweide | [JRC download directory](https://jeodpp.jrc.ec.europa.eu/ftp/jrc-opendata/GHSL/GHS_BUILT_S_GLOBE_R2023A/GHS_BUILT_S_E2020_GLOBE_R2023A_54009_1000/V1-0/). Built-up surface and resident population are different quantities. |
| Settlements | GeoNames `cities500.zip` and README | [GeoNames bulk directory](https://download.geonames.org/export/dump/). The rolling source is frozen locally after successful acquisition. Do not add its place populations on top of GHS-POP. |
| Country masks | Natural Earth Admin 0 Countries, 1:10 million | [Natural Earth](https://www.naturalearthdata.com/downloads/10m-cultural-vectors/10m-admin-0-countries/). Initial statistical masks, not verified historical scenario borders. |

Elevation resolution can be changed explicitly to 30 arcseconds using
`--elevation-arcsec 30` in both plan and fetch. This downloads different files and
**does not delete** an existing 15-arcsecond selection; both count towards the
store cap. Keep the default 15-arcsecond selection for continuity unless a
specific comparison justifies the change.

A partial acquisition is possible with, for example:

```powershell
python .\map-generation\download_raw_data.py plan --only rivers,population,builtup,settlements,countries
python .\map-generation\download_raw_data.py fetch --only rivers,population,builtup,settlements,countries
```

This is explicitly incomplete: it is not enough to produce the complete terrain
map. Full valid group names are `elevation,landcover,rivers,shorelines,population,builtup,settlements,countries`.

## The land-cover version fix

The old downloader required the property `esa_cci_lc:version` to equal exactly
`2.1.1`. The upstream [stactools example item](https://github.com/stactools-packages/esa-cci-lc/blob/main/examples/esa-cci-lc/C3S-LC-L4-LCCS-Map-300m-P1Y-2018-v2.1.1-N79W180/C3S-LC-L4-LCCS-Map-300m-P1Y-2018-v2.1.1-N79W180.json)
uses `v2.1.1`, while the collection summary uses `2.1.1`. This mismatch explains
a plausible cause of the screenshot's rejection; the old message did not print
the actual value, so the exact response from that run is not recoverable here.

Release 1.1.0 normalizes a single optional `v`/`V` and surrounding whitespace. It
still rejects missing values, other versions, wrong collections, wrong years,
missing bands, unsupported hosts and broken pagination. Where a matched-count
field is provided, the downloaded catalogue must contain that many items.

Do **not** remove the version check or switch to a different product to get past
the error. A remaining mismatch now prints the item ID and actual property value
so the adapter can be corrected using evidence.

## Fix for the reported Last-Modified stop (release 1.1.1)

The supplied 1.1.0 log successfully discovered and measured all 76 sources,
accepted the `DOWNLOAD` confirmation, and then stopped on `gmted-mean-15`:

```text
STOPPED: Last-Modified changed or disappeared after planning.
```

The later `verify` reported no completed files because acquisition had not
completed even its first file. That is not evidence of a disk-space problem or
of corrupt downloaded data. The log establishes a header mismatch, but the old
error message does not show whether the header was missing or what the two
values were. We cannot infer that the dataset's bytes actually changed.

`Last-Modified` is server-supplied HTTP timestamp metadata, not a content hash.
See [HTTP Semantics, section 8.8.2](https://www.rfc-editor.org/rfc/rfc9110.html#name-last-modified).
The selected elevation files have reviewed MD5 values pinned from the
[fixed Zenodo record](https://zenodo.org/records/14537811). MD5 is used as a
publisher integrity check, not a claim of cryptographic authentication.

Release 1.1.1 changes only the timestamp treatment for checksum-pinned files:

- It does not send a date-based precondition for a file with a pinned digest.
  A changed/missing timestamp becomes an explicit notice, not an immediate stop.
- It still requires the complete file to match the pinned publisher digest,
  expected byte count and file signature **before** installing the final file.
  SHA-256 is also computed and stored for every completed download.
- Changed/missing ETags, incorrect sizes, invalid resume ranges, unexpected
  transport compression and incorrect checksums still block acquisition.
- Files without a pinned publisher checksum retain strict timestamp checking.
  The script never learns a new trusted publisher checksum from an arbitrary
  response or silently updates the existing pin.
- Compatible partials with the same source, size and recorded digest can resume
  even when timestamps differ. Resumed bodies must have a matching 206 range;
  the assembled full-file checksum still gates installation. A full 200 reply
  to a resume request is never appended to the partial.
- Receipts/partial metadata record planned and received header values. Error
  messages show both values, making any further problem diagnosable.

### Recover this failed run

Replace only the downloader and update this README, leaving `data/raw`, its
store marker, catalogue snapshot, location pointer, receipts and manifests in
place. A failed `fetch` may already have created those small metadata files even
though it completed no dataset downloads. Do not delete them to recover.

```powershell
Set-Location "E:\Project-Echelon"
python .\map-generation\download_raw_data.py --version
python .\map-generation\download_raw_data.py fetch
```

Check for version `1.1.1`, review the refreshed plan and type `DOWNLOAD` when
prompted. A separate `plan` run is optional: `fetch` already performs the same
checks. Wait for **`Selected acquisition complete`**, then run:

```powershell
python .\map-generation\download_raw_data.py verify
```

Do not use `--restart-partials` by default. The failure in the supplied log
occurred during response-header validation, before the first file body was
written by the downloader. A header-only failure does not require clearing
all data or restarting other completed files. An old nonempty partial with
unverifiable identity still needs an explicit reviewed restart.

## Resume, cache and verification

Rerun the same `fetch` command after Ctrl+C or a connection failure. Final files
with valid recorded identities are hash-checked and reused, not redownloaded.
Partial transfer resumes only with matching source/size metadata and either
compatible HTTP validators or the same recorded, pinned publisher digest.
A matching byte-range response is mandatory. Hash-pinned resumed files are
not installed until the whole file matches the pin. Without a publisher pin,
source-header changes still stop instead of mixing remote versions.

`--restart-partials` explicitly discards **downloader-owned incomplete files** and
starts those files again. It never removes completed source files. Review the
new plan before using it because it may increase transfer costs.

Unrecognised pre-existing files are not overwritten or silently accepted as the
correct datasets. An otherwise empty `data/raw` directory containing only
`.gitkeep` and/or `.gitignore` can be used. Suitable downloads elsewhere are not
automatically imported; importing an existing collection needs a separate,
verified migration rather than guessing from filenames.

Checksums freeze the bytes acquired; file signatures and ZIP central-directory
checks do not prove that every geographic layer is semantically correct. ZIP CRC
verification, geometry validity, coordinate systems, coverage and NoData rules
belong to the next inspection/processing stage. `verify` covers recorded files;
it does not prove that an intentionally partial `--only` acquisition is complete.

## Migrating from the external-drive version

The earlier land-cover-version failure during `plan` should not by itself have
created a pinned raw-data store or downloaded bulk files. In contrast, the later
1.1.0 Last-Modified failure occurred during `fetch` after store initialisation:
preserve its local marker/pointer and follow the recovery section above.

An existing valid version-1 **repository** pointer remains compatible. Newly
created pointers use a repo-relative path, making moves within the same volume
simpler. Store and volume identity checks remain enabled.

A pointer to F: is rejected before external files are accessed. This package does
not relocate downloaded data automatically. With no completed external data to
preserve, archive the old small `raw-data-location.local.json` pointer after
reviewing it, leave any external files untouched, and run a fresh repository-only
plan. With actual external data to reuse, stop and plan a verified move first;
do not erase the receipts, manifests or store marker and redownload blindly.

Moving an existing store to another physical volume is likewise a deliberate
migration: preserve all files and receipts, check space and hashes, then update
its location/volume metadata under review. A drive-letter change or copied
manifest is not proof that the correct volume is present.

## Keep bulk data out of Git

Repository-local storage does not mean committing datasets. The downloader adds
a nested ignore file in `data/raw` and preserves existing ignore text. It does
not untrack anything already committed. Merge these suggestions into the root
`.gitignore` only after reviewing existing rules:

```gitignore
/map-generation/data/
/map-generation/output/
/map-generation/*.local.json
/map-generation/.raw-download.lock
/map-generation/**/__pycache__/
```

Keep scripts, tests, source references, small overrides and reviewed region
configurations in Git. Local machine paths, partial downloads and bulk map data
should not be committed. Do not replace the repository's current `.gitignore`.

## Candidate commands and contracts

From the repository root in PowerShell:

```powershell
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py --version
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py plan
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py preflight
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py smoke
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py build --resume
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py validate
.\.venv\Scripts\python.exe .\map-generation\build_northern_italy_candidate.py preview
.\.venv\Scripts\python.exe -m unittest discover -s .\map-generation\tests -p "test_candidate*.py" -v
cargo run -p ech_mapgen --locked -- grid-contract
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-candidate
cargo run -p ech_app --locked -- --scenario=italy-candidate
```

No arguments mean **offline plan**, never generation. `--config` selects a
repository-local configuration; `--output` must be a child of
`map-generation/output`. A missing candidate returns an ordinary loading error;
startup never launches Python. The Original menu and `--scenario=italy` continue
to load their existing assets. Candidate sessions reuse the existing paused
simulation, camera, legend, unit selection and inspector. Selected hexes show
names, number of settlements, 2020 residents and coverage. Rivers are rendered
from the same validated records used by the pure-Rust symmetric query.

The iteration-6 local native Cargo attempts encountered Windows **Access denied** on
build-script filenames, including an approved attempt with a fresh cache.
The installed WSL Rust toolchain successfully accesses the same checkout at
`/mnt/e/Project-Echelon`; no GIS data or checkout was copied. That verification used
that existing toolchain, with `CARGO_TARGET_DIR` under the checkout and
`CARGO_NET_OFFLINE=true`. Native Windows rendering is not claimed by a WSL run.

### Inputs, output and resume

Reviewed region configuration: `northern-italy/candidate.json`. The loaded V2
binary and membership/geometry sidecars supply the grid. Raw sources are
selected from the existing manifest and location/store identity. A matching
full-verification receipt records checksums, file sizes, modification times and
metadata identities; the downloader is run only if that receipt is absent or
stale. Sources are not rehashed per stage or per hex.

Default output: `output/northern-italy-candidate/`. It contains:

- Compatible ECHMAP02 binary, catalogue/rules and exact V2 macro sidecars.
- `candidate-data.json`: versioned modern counts, country portions and GeoNames.
- `candidate-rivers.json`: mandatory canonical shared sides, topology and evidence.
- `terrain-audit.json`: source class fractions, coverage, water conflicts and reasons.
- `candidate-sources.json`: source hashes, config, code and base-asset identities.
- Microhex CSV/GeoJSON, diagnostic geographic rivers and three bounded SVG previews.
- `build_complete.json`, `validation.json` and `validation.md`.

All scratch/checkpoints/caches live in `data/candidate-work/`; raw files and
acquisition metadata are read-only. Candidate output plus old/new staging,
previews and caches share a **2,000,000,000-byte cap**. Checks before/during writes
retain **22,000,000,000 bytes free**. These are hard limits, not measured needs.
Cargo caches and dependencies are measured separately and still consume the
same free-space floor. No cache cleaning or automatic limit increase occurs.
Escaping symlinks/junctions and output paths overlapping raw data are rejected.
GDAL PAM sidecars and PROJ network access are disabled; only local paths are read.

Completed stage checkpoints carry source/config/grid/adapter identities and
content hashes. `--resume` verifies them. Export/preview code is excluded from
the processing-stage key, but remains in output provenance; exports and their
validation always rerun. Interrupted work never replaces a published
candidate. A complete validated staging directory is published by same-volume
rename. Repeating an identical build compares canonical hashes and retains the
working output. A different build preserves the old candidate and stops with
its validated staging path; publish deliberately to another `--output` directory.
Canonical hashes exclude reports, timing, timestamps, local paths and previews.
JSON uses sorted keys, fixed ordering and disallows NaN. Rebuilds test content,
not container metadata or elapsed time.

### Terrain conversion v1

Area intersections use densified actual hex geometry. ESA and GMTED pixel areas
are measured in EPSG:3035; GHSL extensive values use their source Mollweide grid.
No centre-pixel sampling, whole-global arrays, global reprojection copy or
metre-per-degree slope is used. Hex edges are densified at 250 projected metres;
source raster pixel edges use supplied pixel corners. Floating residuals below
the documented coverage tolerance are numerical geometry closure, not missing
coverage normalisation. Missing/unknown land-cover or elevation blocks export.

ESA class-to-channel mixtures are explicit assumptions: classes 30 and 40 use
crop/forest/grass 60/20/20 and 40/30/30; 100 and 110 use forest/grass 60/40 and
40/60; 150/152/153 use bare/grass 85/15; 151 uses bare/forest 85/15. Other classes
map categorically to the eight existing channels. `processed_flag` 0/1 records
baseline processing status; valid land cover is not discarded merely for flag 0.
The COG's flag NoData is 255. See the
[publisher product guide](https://dast.copernicus-climate.eu/documents/satellite-land-cover/WP2-FDDP-LC-2021-2022-SENTINEL3-300m-v2.1.1_PUGS_v1.1_final.pdf).

GSHHG full-resolution coast/lake/island/pond levels 1 through 4 take water precedence.
Non-water source proportions are retained conditionally; a wholly raster-water
cell made land would receive an explicit grass/shrub proxy flag (none occurred).
The report's water conflict is the sum of absolute per-cell water-area differences,
a lower bound on spatial disagreement, not exact polygon symmetric difference.
Lakes and islands remain distinct from ocean nesting.

GHS-BUILT-S contributes built square metres per source pixel, allocated by area.
The urban envelope is `max(ESA built, GHSL built-area fraction)`, capped by land;
remaining terrestrial proportions are rescaled. This candidate-only conversion
is explicit; it does not change the V2 terrain catalogue or thresholds. GHSL
2020 built area is a modern interpolated proxy, not historical urban fabric or
resident population. [JRC units and epoch documentation](https://human-settlement.emergency.copernicus.eu/ghs_buS2023.php).

Mean elevation uses area-weighted mean-product samples; minimum and maximum
use extrema from their respective products. Relief remains maximum minus minimum.
Existing water/snow/urban/natural precedence, 180/500 m relief thresholds and
connected dense-city rule are preserved. The classifier reproduces all 2,230
current V2 records exactly. No roads/rails are inferred: legacy zero fields are
explicitly marked unprocessed/unknown in candidate metadata.

### Population and settlement contract

GHS-POP values are inhabitants per source pixel, allocated by overlap in
Mollweide, with an independently calculated union-footprint total. Source NoData
-200 stays missing, zero stays valid. Border portions use modern Natural Earth
ADM0 polygons; mask gaps retain `UNASSIGNED` residents. GeoNames points are
assigned deterministically to existing hexes; multiple names are retained and
source place population ranks labels only. It is never added to GHS-POP.
[JRC population units](https://human-settlement.emergency.copernicus.eu/ghs_pop2023.php).

The real candidate has 16,166,866.744429 modern residents (rounded total
16,166,867), 97.27114244% valid area coverage, 3,775 places in 1,542 cells and
zero observed difference from the independent footprint total. This is a
regional total, not the population of Italy. Missing coverage is not proof of
water or zero residents.

`historical-targets.example.json` defines the optional sourced table. The library
provides matching-territory validation, full-country raster totals cached by
source/mask/method, country-factor application and deterministic rounding.
Targets must identify the territory, source, year and mask; incomplete or
mismatched denominators fail. No reviewed targets exist here, so the CLI exports
only 2020 values and rejects a non-empty target list until matching masks are
explicitly supplied. Synthetic tests cover scaling and chunk consistency;
no real historical-country scaling is claimed. Urban footprint is unaffected.

### River selection, topology and limits

HydroRIVERS fields are inspected directly; no name, measured width or bridge
field is invented. One archive-backed bounding-box filter read 8,551 halo reaches
in 24.109 seconds. Driver index usage was not instrumented; compressed seeking
costs are included. The reusable regional cache is about 4.47 MB. The global
2.259 GB extracted archive is never unpacked.

Selection is the Po plus reaches with discharge at least 100 cubic metres/s. The Po seed
HYRIV_ID 20507554 is tied to checked-in named OSM evidence, then follows
`NEXT_DOWN`; it is not named by largest discharge. A seven-row/column halo
preserves source joins before publication clipping. Fitting uses continuous
paths on exact shared vertices and sides; unrelated parallel reaches cannot
share edges or acquire proximity-based junctions. Maximum allowed displacement
is 6,000 **projected** metres. The Po's conservative bound is 5,556.667 m.

The real fit has **247 canonical sides**, including **112 continuous Po sides**
and 13 true V2 boundary sides. Of 390 selected reaches, 374 are routed; one
16-reach optional chain cannot satisfy topology/corridor constraints and leaves
66 explicit unresolved sides. The 8,161 below-threshold reaches are outside the
query's stated selection. Symmetric Rust lookup returns Present(class), Absent
within the validated selected domain, or Unresolved. Hydrological flow is
retained separately. Mandatory Po omissions fail loading. Width and bridge
state remain unknown; no movement, combat, bridge or AI rules are added.

### Verification and future work

Generated `validation.json`/Markdown report real source evidence and bounded
workspace timings. `data/candidate-work/verification/` contains exact Rust checks
and loader/render logs when available. A Python preview is not a loader or game
render check. Final executed results are recorded in iteration 6 below.

Europe/world remain future engineering work: wrapping, coverage, historical
territories, global projection and performance are not validated by this candidate.

## Documentation rule for every iteration

**Any contributor or coding agent adding or changing a map-generation script
must update this README in the same change.** Do not defer this to an undocumented
future cleanup. Follow the root `AGENTS.md` first and preserve existing contracts.

For each new or modified script, record its actual filename and version, purpose,
input files, output paths/schema, working command examples, dependencies,
network/offline behaviour, storage/resume policy, tests run and known limitations.
Update the status table and the iteration log below. Keep future work explicitly
marked as planned; remove obsolete commands when behaviour changes.

The downloader does not rewrite this README during runs. Run-specific byte counts
belong in the generated JSON report, not in manually maintained documentation.
This avoids hiding source changes or implying that new processing commands exist
before they have been implemented and tested.

Suggested log template:

```text
### Iteration N — YYYY-MM-DD — release X.Y.Z
Scripts added/changed:
Implemented behaviour and commands:
Input/output or compatibility changes:
Storage/network impact:
Tests actually run:
Remaining limitations and next milestone:
```

### Iteration 8 — 2026-10-01 — V3 geographic registration repair

The shared presentation transform now maps geographic north to Bevy `+X` and
east to `+Z`. The authoritative imported axial coordinates are unchanged.
Independent source tests and native captures demonstrated the old reflection
before repair. The lake exporter now uses a source-water interior point inside
each existing anchor cell. No city coordinates or associations were changed.

The repaired canonical content hash is
`66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33`.
The map binary remains
`3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c`.
The 22 GB free-space floor and 2 GB processing workspace cap remain enforced.
Complete results and runnable reproduction instructions are in the
[registration report](../docs/northern-italy-v3-registration.md).
Earlier iteration evidence below describes those historical runs.

### Iteration 7 — 2026-09-30 — V3 preview and compiler 0.2.0

Implemented configurable urban policy, the Built audit, separate V3 loading,
city/lake identities, selection outlines and bounded labels. Complete changed
files and tuning guide: [Northern Italy V3](../docs/northern-italy-v3.md).
Pre-existing uncommitted work remains preserved; nothing was committed.

V3 retains 2,230 cells and 16 parents. Canonical SHA-256:
`050b5c90bd720ddcdbe04317534b267075086d1c95890c5b518daf6d6a13d8c9`.
The repeat build matched. Policy SHA-256:
`e0ab41748df017589cbd2afa188d5a81f950494d8fcc83c0a78034b74912c041`.
The independently built 35/55 preview was accepted by Rust and has hash
`90173a6c7da9e61ce0521a3e52e1ed2e4d26b6d31119a23b26257ee5256caca7`.
It reused the lake measurement cache.

Measured processing through validation/previews took 58.247 seconds initially,
54.057 on repeat, and 55.490 for the tuned preview. These timers exclude final
Cargo-cache measurement and publication/report writes; they are not end-to-end
shell wall times. Initial workspace peak: 348,307,366 bytes. Subsequent reports,
alternative output and native captures bring the workspace to about 0.48 decimal
GB. Minimum observed free space in the build reports: 72,803,352,576 bytes, above
the 22 GB floor. Cargo caches are separate: 26,728,403,769 bytes at the first V3
build snapshot and 29,359,885,082 bytes after native checks. No exact cache baseline
was captured at turn start. No dependencies were installed and no caches were
deleted. Final measurements are in `preservation.json` and `verification.json`.

The matching full offline receipt covers 76 files / 4,001,978,662 bytes. Source
sizes/mtimes, store identity and metadata hashes are unchanged. All packaged V2
asset hashes match the observation provenance; V2 binary SHA-256 remains
`7809aa2e5873bd0432475b4add175408d37adeec7efeeefd61242aace0883f12`.
The first candidate's canonical hash remains
`056ad57b4f31eb441351095c978bd107ace72a73113d61475f60b4b293295fb6`.
Only urban/terrain class and derived settlement-boundary uncertainty changed
in binary records. Population, rivers, geographic river diagnostics, macro
membership/geometry and terrain catalogue are byte-identical across the first
candidate and both V3 presets. Population remains 16,166,866.744429 in 2020,
with 97.271142% area coverage: 46 cells have no valid coverage, 25 have partial
coverage. The complete Po remains 112 sides within 247 canonical river sides;
66 optional sides remain unresolved.

Executed in native Windows PowerShell using the existing root `.venv`:

```powershell
.\.venv\Scripts\python.exe -m unittest discover -s map-generation/tests -q
# 108 passed, no skips; dependency deprecation warnings from Rasterio/Affine.
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py --version
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py
# Version 0.2.0; no arguments printed a plan without building.
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preflight --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py smoke --variant v3
# Passed. Smoke IDs: 9510422, 9604509, 9634249, 9758060.
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py reclassify --variant v3
# Executed twice: published, then canonical hash MATCH.
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py reclassify --variant v3 --urban-policy map-generation/data/candidate-work/urban-policy-35-55.json --output map-generation/output/northern-italy-v3-35-55
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py validate --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py compare --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preview --variant v3
# All passed; tuned preview: 61 town / 25 city cells.
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
# All passed: ech_app 455, ech_core 68, mapgen CLI 2, ech_sim 603.
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
# 13 and 8 passed. Direct rustfmt --edition 2024 --check covered 29 include! files.
cargo run -p ech_mapgen -- validate assets/scenarios/northern_italy
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-candidate
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3-35-55
# All accepted; candidate/V3 retains explicit optional-river warnings.
$env:ECH_OVERVIEW_CAPTURE = '1'
cargo run -p ech_app -- --scenario=italy-v3
# For an interactive shell afterwards: Remove-Item Env:ECH_OVERVIEW_CAPTURE
# Native capture passed; this flag is only for the bounded developer probe.
git diff --check
# Passed with LF/CRLF conversion notices.
```

Focused tests additionally covered label layout, selected-area mesh reuse,
policy readout, panel fit, menu routes, missing assets, session reset, both
denominators, invalid metrics/coverage, source identity, cache invalidation and
malformed place records. Earlier integration test/format failures were fixed;
the final suite passed. Historical downloader/inspector tests remain absent.

Native screenshots in `output/northern-italy-v3/captures/` show Milan, Garda,
selected associations, the Po, macro overview and terrain-only presentation.
The first expanded inspector exceeded its inherited background; V3 now uses
a larger panel. The final native probe checks shaped text in physical pixels
against its padded panel, verifies map identity and river mesh, and proves
unchanged authoritative state, idle cache and empty command queue. Final GUI
log: `data/candidate-work/v3-verification/native-v3-dpi-checked.log`. PNG/SVG
previews were visually inspected; full command logs share that directory.

Known limits: experimental preset; approximate city association; eight smaller
lakes lack reviewed names; historical population unavailable; optional river
gaps unresolved. The native Italy view inherits an **east-west reflection**
from the pre-existing importer/layout/camera mapping (north up, east left).
Geographic SVGs are east-right. The requested coordinate contract was preserved;
the discrepancy is documented, not concealed. Europe/world generation and
streaming remain future work.

### Iteration 6 — 2026-09-30 — candidate compiler 0.1.0

Added `build_northern_italy_candidate.py`, six `ech_mapgen` package files,
the reviewed regional configuration, a historical-target interface example and
four deterministic test modules. Added a mandatory candidate-data/river loader,
symmetric shared-side river queries, read-only Rust grid/validation commands,
the opt-in `--scenario=italy-candidate` route and candidate inspector/legend text.
Original and V2 remain separate. No simulation, dependency, downloader or raw
source changes were required.

The actual footprint is the whole connected V2 domain: 2,230 cells, 16 parents,
6,502 reciprocal neighbour pairs and 376 exposed domain sides. Approximate
polygon extent is 7.59693 E to 10.90468 E, 44.12165 N to 46.39612 N. Four parents
have 217 children; twelve retain their original clipping. Python agrees with
the Rust grid exporter on every current ID, neighbour, corner and centre,
including negative local coordinates. There are no candidate-only omissions.

Real data results: 15 existing terrain categories, 369 urban cells (80 city),
3,775 named places, 16,166,866.744429 allocated 2020 residents, 97.27114244%
population coverage and zero observed conservation difference. The river graph
contains 247 sides and a continuous 112-side mandatory Po path. Sixty-six sides
remain explicitly unresolved from one optional 16-reach chain. Modern population
is unscaled; historical residents remain unavailable. Source-year proxies and
water disagreements remain visible in the reports.

Verification used the installed Windows Python and the installed WSL Rust
toolchain against the same checkout. All 69 candidate Python tests passed.
The old downloader/inspector discovery commands ran but found **zero tests**:
those historical fixture files are absent here. Their old pass counts are not
repeated as current evidence. Python compilation passed. The Rust verification
script records fmt/check/Clippy/workspace tests and the macro, overview, river
and candidate filters. Direct `rustfmt --edition 2024 --check` covers all 29
included Rust files. Exact final outcomes, hashes, timings, disk measurements,
loader results and screenshots are in the generated validation/integration
reports beside the candidate.

Final executed Rust results: fmt/check/Clippy and all **1,109 workspace tests**
passed (446 app, 58 core, 2 CLI, 603 simulation). Focused filters passed:
macro 13, overview 8, rivers 2, candidate 4. The actual loader accepted the
candidate and unchanged V2; session tests also exercise Original/V2 switching.
The final native capture passed in **63 seconds** and all five images were
visually inspected, using bounded viewing derivatives for the two large images.

The final fresh build took **524.245 seconds** (terrain 435.769 s, population
45.831 s, river fitting 3.140 s), reusing the already validated 4.47 MB regional
river cache. A **33.796-second** checkpoint-assisted repeat matched canonical
SHA-256 `056ad57b4f31eb441351095c978bd107ace72a73113d61475f60b4b293295fb6`.
The ECHMAP02 binary SHA-256 is
`89943cf7c5d3b48af5df1e16331d5050a8d2884dc24d1263de3a57f270ede675`.
The final source build observed a 254.612 MB candidate workspace peak and
84.316 GB minimum free space; retained screenshots and previous publications
increase final workspace use, recorded by the integration report. Separate
allocated Rust caches measured up to 12.236 GB (WSL; 12.214 GB finally) and
0.056 GB (native attempt).
No installation or cache deletion was performed. Output/provenance hashing
excludes timing diagnostics and screenshots; the capture's runtime files were
compared byte-for-byte with the fresh final build.

Native Windows Cargo attempts failed with OS error 5 on build-script filenames.
WSLg provides a native Linux application window using software Vulkan
(`llvmpipe`); this does not establish native Windows rendering or GPU performance.
An initial capture failed its close-view projection assertion. A later capture
switched to V2 and was rejected. Its trigger was not identified. The candidate
capture probe now isolates input and verifies candidate identity plus river
mesh presence at every screenshot. Ordinary application controls are unchanged.
The checked capture sequence selects Milan, shows macro overview and terrain-only
views, then frames a Po edge, while asserting unchanged authoritative state and
an empty command queue. Invalid captures remain identified in local work storage.

Exact PowerShell entry points for the verified local toolchains:

```powershell
.\.venv\Scripts\python.exe -m unittest discover -s map-generation/tests -p "test_candidate*.py" -v
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preflight
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py build --resume
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py validate
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preview
wsl.exe --distribution Ubuntu-22.04 --exec bash -lc 'cd /mnt/e/Project-Echelon && CARGO_TARGET_DIR=/mnt/e/Project-Echelon/target/candidate-wsl CARGO_NET_OFFLINE=true cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-candidate'
wsl.exe --distribution Ubuntu-22.04 --exec bash -lc 'cd /mnt/e/Project-Echelon && CARGO_TARGET_DIR=/mnt/e/Project-Echelon/target/candidate-wsl CARGO_NET_OFFLINE=true cargo run -p ech_app --locked -- --scenario=italy-candidate'
```

Omit `--resume` to repeat source aggregation; use a fresh `--output` child when
reviewing changed code/configuration. An identical default build is retained.
Full-country denominator tests now reject missing/invalid source and mask hashes,
incomplete coverage and territory mismatches before scaling. No real historical
target table or whole-world processing was added. Lake-linked source continuity
is retained, but river fitting is not independently constrained to GSHHG shorelines.
No width, bridge status, combat penalty or routing rule is inferred from the fit.

### Iteration 5 — 2026-09-29 — inspection reviewed; documentation only

Updated this README from the supplied local inspection result: 76 recorded
files, 76 without file errors, six warnings, 4.002 GB of sources and approximately
98.339 GB free at the end of that run. The warning list identifies two raster
entries in each of the three elevation files. Their detailed JSON is still
needed before classifying those entries as auxiliary arrays or elevation data.

No Python files, raw files, dependencies, schema or gameplay code changed.
No new tests were run in this documentation-only iteration. Prior test counts
below belong to their stated releases and have not been rerun here. No candidate
map has been generated or tested. Added a bounded candidate scope and the
specific source context needed to implement it without guessing the game grid.

Reference for the possible auxiliary-array explanation:
[GDAL NetCDF subdatasets and georeferencing](https://gdal.org/en/stable/drivers/raster/netcdf.html).
This documents general driver behavior, not the contents of the user's files.

### Iteration 4 — 2026-09-29 — inspector 0.1.0; downloader unchanged

The supplied live log now reaches file 76/76 and `Selected acquisition complete`:
4.002 GB (3.727 GiB) in `map-generation/data/raw`. Timestamp notices on the three
elevation files were followed by `Saved and verified`. The log does not include
a later post-download offline `verify` result, so that is not claimed here.

Added `inspect_raw_data.py`, `requirements-inspect.txt`,
`tests/test_source_inspector.py`, `INSPECTION_TEST_RESULTS.txt`, and an ignore-rule
merge reference. Existing raw files, downloader 1.1.1 and game scripts are
unchanged. Added documented offline inspection/doctor commands and small JSON/MD
reports. No extraction, new source requests, world-raster materialization, grid
creation, terrain classification or historical scaling is performed.

All **33 inspection tests passed** on Linux with small synthetic GeoTIFF, zipped
GeoTIFF, zipped Shapefile, GeoNames, classic NetCDF and compressed HDF5/NetCDF4-like
fixtures. Tests also check path/identity/size handling, disk guards, reports and
that raw bytes remain unchanged. The NetCDF fixtures are not the production
GMTED files. The original four-gigabyte store and Windows platform were not
available in the authoring container. See `INSPECTION_TEST_RESULTS.txt` for actual
versions and checks. This is a new suite, not a rerun or replacement of the earlier
90 downloader tests. `scipy` and `h5py` are only optional test-fixture constructors;
they are not inspector runtime requirements.

Next: run downloader verify and the inspector, review the report, and supply the
existing Northern Italy grid/export contract before generating a candidate map.

### Iteration 3 — 2026-09-29 — downloader 1.1.1

Changed `download_raw_data.py`, updated this README and added
`tests/test_raw_downloader_v111.py`. The user's full plan measured 4.002 GB,
but the first elevation download stopped because a Last-Modified header
changed or disappeared between planning and transfer.

Added narrowly scoped checksum-pinned timestamp handling, omitted unstable
date preconditions for pinned sources, retained mandatory full-file digest and
range checks, and added planned/received header diagnostics. Partial sidecars
now record publisher pins and the latest checked response headers; completed
receipts include those observations. Existing manifests, location pointers,
completed files and legacy partials with matching validators remain compatible.
No data sources, disk caps, storage location or map-processing logic changed.

The full **90-test offline suite** and Python compilation/3.10 syntax checks
passed; see `TEST_RESULTS.txt`. Synthetic responses reproduce both a changed
and a missing Last-Modified field, and corrupted content still fails the
publisher checksum. Direct live header probes were attempted but the authoring
container could not resolve the source hostname. No live end-to-end download
or Windows-drive run was performed. Public source documentation and the
publisher's listed digests were checked through the web tool separately.

### Iteration 2 — 2026-09-29 — downloader 1.1.0

Changed `download_raw_data.py` and added this folder-level guide and the expanded
`tests/test_raw_downloader.py` suite. Fixed the optional-v land-cover version
mismatch without disabling source pinning. Removed external storage selection;
all bulk writes are repository-local. Added offline `status` and `--version`,
repo-relative new store pointers, explicit 10 GB acquisition caps, preserved
20+2 GB free-space guardrails, and saved blocked size plans after probing.

The acquisition dataset selection is unchanged. Existing game simulation,
terrain catalogue, micro/macro grid and map-generation implementation are not
modified. Offline tests and compilation checks are recorded in `TEST_RESULTS.txt`.
A live end-to-end data acquisition and Windows/WSL execution were not performed
in the authoring environment; actual free space and source access must be checked
by running `status` and `plan` on the user's computer.

### Iteration 1 — initial downloader supplied before this revision

Implemented global source discovery, budgeted acquisition, cached manifests,
resumable transfers and local verification. Used automatic repository/external
drive selection and a strict prefix-free land-cover version comparison. Those
two behaviours are superseded by iteration 2. No terrain/river/population map
processing was delivered in that downloader.

## Run the offline tests

From the repository root:

```powershell
python -m unittest discover -s .\map-generation\tests -p "test_raw_downloader*.py" -v
python -m py_compile .\map-generation\download_raw_data.py
```

Tests use temporary directories and synthetic network responses, never live GIS
data. Their small temporary files may use the operating-system test temp folder;
this is not where the production downloader stores data. Compilation creates a
small local `__pycache__` entry. No game or cargo build is required.

## Run the new inspector tests

```powershell
.\map-generation\.venv\Scripts\python.exe -m unittest discover -s .\map-generation\tests -p "test_source_inspector.py" -v
.\map-generation\.venv\Scripts\python.exe -m py_compile .\map-generation\inspect_raw_data.py
```

The runtime dependencies exercise GeoTIFF/Shapefile handling. Two fixture tests
skip when their optional creators `scipy` and `h5py` are absent; do not confuse a
skipped fixture with a production source-validation success. Tests create small
synthetic files in the system test temp directory and never contact providers.

Inspection implementation references: [Rasterio installation](https://rasterio.readthedocs.io/en/stable/installation.html),
[GDAL ZIP virtual filesystem](https://gdal.org/en/stable/user/virtual_file_systems.html),
[Rasterio windowed reads](https://rasterio.readthedocs.io/en/stable/topics/windowed-rw.html),
[Fiona metadata/schema API](https://fiona.readthedocs.io/en/latest/manual.html),
and [pip binary-only installation](https://pip.pypa.io/en/stable/cli/pip_install/).
