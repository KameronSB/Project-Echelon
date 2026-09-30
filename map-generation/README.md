# Project Echelon — Map generation

**Downloader: 1.1.1 (unchanged) · Source inspector: 0.1.0 · Documentation iteration: 5 · Updated: 29 September 2026**

Build one shared offline-data pipeline for Northern Italy, Europe and the world.
Keep source downloads and processing workspace inside this repository, with
explicit disk budgets. Preserve the game's existing grid, terrain catalogue and
export contracts when the processing stages are implemented.

This README belongs at `Project-Echelon/map-generation/README.md`, alongside
`download_raw_data.py` — not in the Rust repository root. The working folder in
the supplied screenshot is named `map-generation`; do not create a second
`mapgen` folder just for this update.

## Current status

The user has now run source inspector **0.1.0** against the downloaded store:
**76 recorded files, 76 files without inspection errors, zero file errors,
and six warnings**. Recorded source bytes are **4,001,978,662** (4.002 decimal GB).
The supplied terminal output reports **98,339,160,064 bytes free at inspection
completion**; this is a past measurement, not a reservation for future builds.

All six warnings concern `Raster 2` and `Raster 3` within the three GMTED
NetCDF files (minimum, mean and maximum). Their coordinate reference systems
were not recognized. The Markdown summary does not identify those variables
or their dimensions. Do not assume the elevation is broken, but do not ignore
these warnings before using elevation in a candidate map.

The detailed JSON report is needed to distinguish auxiliary coordinate/bounds
arrays from the actual elevation raster and confirm its spatial metadata.
GDAL's NetCDF documentation explicitly shows coordinate-bound arrays appearing
as subdatasets. That is a possible explanation, not yet a diagnosis of these
local files. Do not assign EPSG:4326, an identity transform, or a guessed global
extent merely to make a warning disappear. Select the actual elevation variable
by metadata, not by its subdataset number, and verify coordinates, orientation,
NoData, scale/offset and units before aggregation.

No new downloads, extraction or source changes are indicated by this report.
The inspector has not generated a map or scaled population. The supplied
inspection output is not a fresh whole-file hash verification result; run the
downloader's offline `verify` once if it has not already been completed.

**This is a documentation-only iteration.** Downloader **1.1.1** and inspector
**0.1.0** are unchanged. No new processing script, playable candidate, or game
integration is delivered or claimed here. Existing `ech_mapgen/` code and the
Rust grid/loader have not been supplied for review.

Next milestone: a small Northern Italy candidate on the existing game grid,
with elevation interpretation and grid/export compatibility established first.
The JSON inspection report plus the current generator/configuration and relevant
Rust grid/loader definitions are the required inputs for that implementation.
There is no need to rerun the whole inspection just to share its existing JSON.

| Delivered file | Status | Purpose |
|---|---|---|
| `download_raw_data.py` | Implemented, release 1.1.1 | Plan, download, resume and verify the shared global raw-data selection. Repository-only storage. |
| `tests/test_raw_downloader.py` | Implemented | Original 60 offline regression tests. |
| `tests/test_raw_downloader_v111.py` | Implemented | 30 timestamp/checksum/resume regressions, including a synthetic full fetch followed by offline verify. |
| `inspect_raw_data.py` | Implemented, release 0.1.0 | Inspect the existing store, open GIS layers, report metadata without extracting or modifying raw data. |
| `requirements-inspect.txt` | Added | Compatible ranges for NumPy, Rasterio and Fiona; not an exact version lock. |
| `tests/test_source_inspector.py` | Added | 33 offline tests using small synthetic inputs; no production dataset included. |
| `INSPECTION_TEST_RESULTS.txt` | Added | Actual inspection test output and platform/data limitations. |
| `README.md` | Maintained guide | Commands, source inventory, storage policy, current status and iteration history. |
| `TEST_RESULTS.txt` | Release evidence | Actual local test output and limitations. |
| `gitignore-additions.txt` | Optional merge reference | Suggested rules for the **root** `.gitignore`; never replace existing rules wholesale. |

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

## Processing roadmap — not runnable yet in this delivery

These are planned interfaces, not a claim about the unseen `ech_mapgen` code.
Before adding scripts, inspect and reuse existing code instead of creating a
competing pipeline.

| Next stage | Required result before calling it complete |
|---|---|
| Raw-source inspection | Metadata scan completed locally with six GMTED warnings. Review their JSON entries and test valid coverage in the candidate footprint; metadata readability alone is not a coverage or pixel-quality audit. |
| Grid contract | Read `AGENTS.md`, current map documentation, microhex geometry, stable IDs, game export format and actual macro membership. Radius 8/217 members remains a provisional expectation, not permission to replace the algorithm. |
| Terrain aggregation | Small-area test first; area-aware fractions, explicit mixed-class rules, relief/slope measurements, stable mapping to the existing terrain catalogue. |
| River fitting | Connected river paths along shared microhex sides, one canonical record per side; the renderer and Rust crossing queries use the same geometry. Preserve tributary joins and test the Po. |
| Settlements and population | Named places plus built-up surface; area-aware population allocation; preserve totals and avoid double counting. |
| Export and validation | Separate candidate assets; deterministic ordering and hashes; no overwrite of the working map before review; reports and small previews. |
| Europe/world expansion | Reuse raw sources and algorithms. Explicitly resolve global projection, wrapping and world-grid constraints; do not infer worldwide feasibility from a working Italy crop. |

The agreed population approximation is:

```text
country scaling factor = historical target population
                         / sum of modern raster population over matching territory

estimated historical population at a location = modern population * country factor
```

Compute the denominator over the whole matching country, not only a regional
crop. Store target year, source year, source reference and mask version; round
deterministically and preserve totals. A uniform multiplier preserves modern
settlement patterns and does not reconstruct historical urban footprints. Do
not invent historical targets or silently treat mismatched boundaries as equal.

## Next milestone after inspection

### Required source context

Share `reports/raw-data-inspection.json`, the current Northern Italy generator
entry point and configuration, its shared `ech_mapgen` modules, root `AGENTS.md`,
current Northern Italy map documentation, and the relevant Rust terrain/grid/map
loader definitions. A small source-only ZIP is sufficient. Exclude raw data,
virtual environments, `target`, `.git`, secrets and large generated map assets.
A small schema example or export header is more useful than a huge binary map.
If a relevant source file lives outside `map-generation`, include that file too.

The JSON contains subdataset names, CRS, transforms, bounds and other fields not
shown in the Markdown summary. It should normally let us examine the GMTED issue
without downloading or uploading the raw elevation files.

### Candidate scope (proposed, not implemented)

Choose a connected patch within the existing Northern Italy extent containing a
stretch of the Po, at least one named settlement and useful terrain variation.
Aim for roughly **1,000–3,000 microhexes**, adjusted to complete existing macrohex
memberships wherever the current map boundary permits. The exact location and
count depend on the existing configuration; these are not a new global grid.

Preserve the current CRS, origin, orientation, hex-size convention, axial/offset
coordinates, IDs, neighbor order, terrain enum and macro membership. Radius 8
remains a project-history working assumption: a complete eight-ring cluster has
217 cells, but do not construct overlapping radius-eight disks or replace the
existing parent assignment. Record legitimately partial boundary macros.

Implement the candidate in these stages:

1. Resolve the selected elevation variables and reproduce a known sample of
   current game hexes/IDs. Read only the necessary local source windows and
   explicitly validate coverage; handle missing values separately from zero.
2. Compute area-aware land-cover fractions, elevation/relief and built-up
   measurements using the existing terrain catalogue. Keep source mixtures and
   classification decisions auditable. Add named settlements and population
   from the 2020 baseline; do not claim historical scaling until targets exist.
3. Fit river reaches to connected shared-hex-edge paths, preserve tributary
   connections, and export canonical symmetric edge records. A geographic river
   overlay is diagnostic only until it agrees with the gameplay crossing lookup.
4. Export and load a separately selectable candidate using the actual game
   format. Keep existing assets and scenario selection unchanged by default.
   Update this README alongside the new script with actual commands and tests.

Planned output location: `map-generation/output/northern-italy-candidate/`.
This directory is a proposed destination, not an existing generated map.
Expected deliverables are the compact candidate asset, source/configuration
manifest, terrain/river/settlement previews and a validation report. Report
elapsed time, peak workspace use and any unresolved cells/edges. Verify shared
IDs, complete/partial macro memberships, terrain fractions, source coverage,
river symmetry/continuity, population totals and game-loader compatibility.

### Storage and population rules

Reuse `map-generation/data/raw` without redownloading, duplicating global
sources, or unpacking the whole collection. All new output, scratch and caches
must stay inside the repository; there is no F: fallback. Retain the 22 GB
free-space floor. Before processing, print a working-storage estimate and a
configurable candidate-only budget; an initial **2 GB new-workspace cap** is a
proposed guardrail, not a measured requirement or a limit currently enforced by
a processing script. Stop and report if that budget proves inadequate.

The population raster is a **2020 baseline**. To scale it, calculate each
country's multiplier from the full modern-raster population over matching
territory, not the small Northern Italy crop. Historical target counts and their
sources remain separate required inputs. Keep the modern values unchanged and
record any scaled values as estimates. Missing targets must not silently turn
into zero population or a claimed 1935 reconstruction. Cache country totals for
reuse across regional builds; do not require a worldwide hex build first.

Europe and the world will reuse these source bytes and processing components.
Their grid/projection choices, wrapping, coverage and runtime scale remain
separate engineering decisions, not claims proven by this inspection.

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
