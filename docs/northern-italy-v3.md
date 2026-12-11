# Northern Italy V3: urban policy and named places

Free Play and Defence of Piacenza use this map. For the frozen package and its
source credits, see the [V3 installation guide](northern-italy-v3-package.md).

To inspect the original V3 terrain sandbox, open **Developer / Legacy** in the
scenario browser or use its direct launch alias from the repository root.

```powershell
cargo run -p ech_app
# Or open it directly:
cargo run -p ech_app -- --scenario=italy-v3
```

The menu retains Original and checked-in Northern Italy V2. The earlier candidate
is still available through `--scenario=italy-candidate`. Missing V3 data produces
a loading error, never generation during startup. All sessions start paused.

## What “Built” means

The existing candidate's binary `built_fraction` is a **combined urban-envelope
proxy**, not literal building coverage. It combines two different observations:

- ESA CCI/C3S 2020 class 190: the area of pixels classified as urban land cover,
  allocated by polygon overlap in EPSG:3035.
- GHS-BUILT-S R2023A 2020: built-up surface in square metres per 1,000 m
  Mollweide source pixel. Counts of square metres are allocated by pixel/hex area
  overlap, then divided by the whole hex area in that source CRS.

The existing source-conversion policy uses GSHHG water and preserves the
relative proportions of observed non-water land cover:

```text
E = original ESA urban fraction of the entire hex
L = sum of original ESA non-water fractions
W = GSHHG water fraction of the entire hex
G = allocated GHS built-up square metres / whole-hex Mollweide area
B = min(1 - W, max(E * (1 - W) / L, G))
```

If `L` is zero, the ESA urban term is zero; the pre-existing documented natural
land proxy remains separate. V3 preserves this version-1 conversion and every
measured source fraction. It does not relabel `B` as GHS building footprint.

The old tooltip showed `B`, while classification tested `B / (1 - W)`. V3 shows
both fractions, the independent ESA/GHS inputs, source coverage and the loaded
policy. A pure-water hex has no non-water denominator; its value is unavailable.
Incomplete or unknown urban-source coverage rejects V3 classification instead
of becoming zero or being normalised away. The tolerance is 0.000002 for polygon
round-off. Population coverage is independent and can be incomplete.

For example, Milan's source-point cell `9654050` has 90.86% ESA urban land cover
and 32.66% GHS footprint coverage; the combined proxy is 90.86%. This distinction
is why a 40/60 threshold for this proxy must not be transferred to literal
building footprints.

## Configurable preview policy

The small policy file is
[`urban-policy-preview.json`](../map-generation/northern-italy/urban-policy-preview.json).
The regional configuration is
[`v3.json`](../map-generation/northern-italy/v3.json). It resolves that policy into
the exported `terrain_rules_used.json`. Python and Rust validate the policy's
version, metric, denominator, finite ordered thresholds and component size.
Other terrain rules retain their V2 values.

The initial **experimental preview**, not a promoted general terrain rule, is:

```json
{
  "policy_version": 1,
  "metric": "combined-built-proxy-v1",
  "denominator": "whole_hex",
  "town_threshold": 0.4,
  "city_threshold": 0.6,
  "city_min_component": 2,
  "missing_coverage": "reject"
}
```

Thresholds are inclusive. A city needs at least the configured number of
adjacent qualifying dense cells; an isolated qualifying cell stays town.
Water and snow retain special-surface precedence. `nonwater` is the other
supported denominator. The metric is deliberately restricted to the audited
combined proxy; a new source metric needs a separate supported contract.

The export records the effective policy and its canonical SHA-256. Python
validation recomputes that hash. Rust validates the hash's representation and
exact equality between metadata and parsed rules; it does not recompute SHA-256.
The canonical map content hash also includes the rules and observation sidecar.
There are no new dependencies or networking systems.

### Comparison using the same cached observations

| Policy | Town | City | Total urban |
|---|---:|---:|---:|
| Current 10/35%, non-water | 289 | 80 | 369 |
| 10/35%, whole hex | 288 | 76 | 364 |
| 35/55%, whole hex | 61 | 25 | 86 |
| **40/60%, whole hex — preview** | **45** | **24** | **69** |
| 50/70%, whole hex | 26 | 14 | 40 |
| 40/60%, non-water | 46 | 24 | 70 |

The denominator alone changes five visible urban cells at the original
thresholds, and one at 40/60. Most of the difference comes from raising the
thresholds. No target number of urban cells is imposed. Generated
`urban-policy-comparison.json` includes every changed ID, exact source values,
source coverage, and centre/fringe/rural/coastal/lakeside selection criteria.
Its SVG shows all six policies side by side.

## Build, tune and explicitly reload

The verified observation candidate must already exist at
`map-generation/output/northern-italy-candidate`. V3 pins its canonical hash and
checks source/grid identities. It reclassifies those observations; it does not
repeat raster allocation, population allocation or river fitting. A missing or
different observation artifact fails with a clear error and needs a reviewed
configuration change, never an automatic download.

```powershell
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preflight --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py reclassify --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py validate --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py compare --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preview --variant v3
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3
```

For a tuned preview, copy the policy JSON to a repository-local configuration,
edit its values, and choose a new output directory. For example:

```powershell
Copy-Item map-generation/northern-italy/urban-policy-preview.json map-generation/northern-italy/urban-policy.local.json
# Edit urban-policy.local.json, then:
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py reclassify --variant v3 --urban-policy map-generation/northern-italy/urban-policy.local.json --output map-generation/output/northern-italy-v3-tuned
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3-tuned
cargo run -p ech_app -- --scenario=italy-v3 --v3-preview=map-generation/output/northern-italy-v3-tuned
```

Changing a policy recomputes classification, connected city associations,
exports and previews. Measured lake portions have a separate cache whose key
excludes urban thresholds; source/grid/name/geometry changes invalidate it.
The source observation hash stays fixed. Old/new outputs and caches all count
towards the existing 2 GB workspace cap and 22 GB free-space floor.

Publication is a same-volume rename of a validated staging directory. Existing
different output is preserved, and the command reports the staged alternative.
Repeat builds compare canonical content hashes. No-argument invocation prints a
plan. The app loads an immutable snapshot for each new session; it does not watch
files or reclassify a paused battle. Close/relaunch for an explicit preview reload.

## City and lake identity

The initial preset has 25 major-city anchors (GeoNames population rank at least
50,000; neighbourhood records excluded), with 65 associated urban hexes. City
association follows connected classified urban cells from a source-point anchor,
within 20 km in the unchanged projected grid. Competing anchors resolve by
fewest neighbour steps, larger source population rank, then stable GeoNames ID.
These are bounded approximations, not administrative city boundaries.

Milan spans eight associated hexes, Turin five, Genoa two, Brescia four and
Bergamo eight. Four cities remain point labels because their anchor hex is not
qualifying urban terrain. Rural cells are never urbanised by names; no town
rings are invented. GeoNames population ranks labels only and is not added to
resident counts.

Eight explicit, sourced GSHHG name overrides cover Garda, Maggiore, Como,
Lugano, Iseo, Orta, Idro and Varese. Names are reviewed geographic associations:
GSHHG supplies geometry/IDs, not names. Override evidence URLs and interior
check points are in `v3.json`. Named lake membership requires at least 10% actual
cell overlap with the lake after island exclusions. There are 68 such cells;
shore cells can retain land terrain. Smaller unnamed lakes are reported as
unnamed. The selected-cell inspector says **Lake portion** with its fraction.

Labels use one primary anchor per identity, screen-space decluttering and
existing UI exclusion regions. Selecting a city/lake member outlines associated
cells with a retained batched mesh. These presentation operations do not change
terrain, residents, unit orders or simulation state.

### Geographic registration repair (iteration 8, 1 October 2026)

The inherited east–west reversal is corrected in the shared presentation
conversion. The authoritative importer remains unchanged: `q = row - 1939`,
`r = -(col + ceil(row/2)) + 2604 + ceil(1939/2)`. Source columns increase east
and rows increase north. The old world conversion mapped north to `+X` and east
to `-Z`. The Italy camera (yaw -90°, pitch 75°) displays `+X` up and `+Z` right,
so the entire terrain, rivers, units and place anchors were reflected. A rotated
camera retained the incorrect handedness; this was not a place-name mix-up.

`ech_app::map_layout` now maps `(q,r)` to
`(X,Z) = (1.5*q, -sqrt(3)*(r+q/2))`, in units of one hex side. The inverse used
by picking and exact frontline corner conversion use the same convention.
No authoritative coordinates, stable IDs, loaded macro membership, terrain
measurements or simulation commands changed. This shared presentation repair
also corrects existing scenarios' ground-plane orientation.

Independent analytic Mercator/hex tests checked all 2,230 grid centres and all
3,775 frozen settlement associations. GeoNames settlement records, not similarly
named administrative regions, resolve Turin→9614413, Milan→9654050,
Bergamo→9678817 and Brescia→9663968. City anchors deliberately remain their
containing cell centres; their original geographic points and any resulting
subcell displacement are retained separately in the audit. Urban membership,
label language, priorities and layout do not select or move these anchors.

A separate lake anchor defect was also proven: the maximum-water-fraction
cell centres for Como, Orta and Varese fell outside their correct named water
polygons. `candidate_places.py` 0.2.0 now exports an `anchor_lonlat` interior
point and `anchor_policy: lake_interior_point` for each of the eight lakes,
inside the clipped water portion of its existing anchor cell. Source IDs,
anchor cell IDs, members and measured fractions stay unchanged. Islands and
multipart geometry remain respected. The Rust loader validates geographic
point containment; presentation converts each point once when the session loads.
Old sidecars without these optional fields retain explicit cell-centre anchoring.

The native diagnostic is opt-in:

```powershell
$env:ECH_GEOGRAPHIC_CAPTURE = 'after'
cargo run -p ech_app -- --scenario=italy-v3
Remove-Item Env:ECH_GEOGRAPHIC_CAPTURE
.\.venv\Scripts\python.exe map-generation/audit_v3_geographic_places.py --help
```

It shows fixed anchor markers and source-derived N/E directions. Diagnostic
labels have a fixed offset with collision avoidance and edge clamping disabled;
offscreen anchors stay offscreen. Six captures exercise ordinary, top-down,
zoom/pan/resize/UI scale, rotation and restored normal layout. Normal layout
retains its bounded cache and stable priorities, hides rejected labels, and caps
label-centre displacement at 72 logical pixels in `LabelLayoutSettings`.
Entities resolve cached records by stable place ID. Geographic signs are code
invariants, not presentation tuning.

The previous package is preserved at
`map-generation/output/northern-italy-v3-before-registration`. The repaired
default package is still `map-generation/output/northern-italy-v3`; it is read
from disk for a new session, never embedded or substituted from V2. Rebuilds use
the existing `reclassify --variant v3` command above and cached inputs. A
different existing output is preserved by the staging/publish workflow.
See [the registration report](northern-italy-v3-registration.md) for exact
hashes, executed checks, before/after coordinates, screenshots and limitations.

## Population, rivers and larger regions

All 2,230 cells retain a population record. The 2020 baseline totals
16,166,866.744429 allocated residents, deterministically rounded to 16,166,867.
Coverage is 97.271142%; 46 cells have no valid raster coverage and 25 have partial
coverage. Missing observations remain unknown; zero allocated residents is not
proof of an empty area. No reviewed historical targets exist, so these are not
1935 populations and do not drive recruitment or economic gameplay.

The 247 canonical river sides and continuous 112-side Po path are unchanged.
The existing 66 unresolved optional sides remain reported. Rivers use the same
records for Rust queries and rendering; V3 does not refit them or add gameplay
penalties, width measurements or bridges.

**Europe is feasible as a further offline milestone**, with reusable source
adapters, area allocation, classification and identity rules. It needs a reviewed
footprint/grid membership, coverage audit, bounded regional caches, partitioned
processing, river fitting across chunk boundaries and measured runtime costs.
The present all-cells export/mesh setup should be profiled before expanding it
to a continent. The Italy build is not a continent performance benchmark.

**A world map needs additional grid and runtime work.** The inherited grid
metadata has 4,952 columns and 2,814 rows (13,934,928 lattice slots), with nominal
latitude limits of 58 S to 72 N. This is not complete global/polar coverage;
GMTED itself covers approximately 56 S to 84 N. Global seams, wrapping,
projection distortion, clipped membership, source gaps, river continuation and
render/simulation streaming need explicit contracts and testing. No Europe or
world map was generated or validated by this V3 work.

## Verification evidence

Generated evidence lives in `map-generation/output/northern-italy-v3/`:
`validation.json`, `validation.md`, `urban-policy-comparison.json/.md/.svg`,
`terrain-audit.json`, `urban-observations.json`, `candidate-places.json`,
`preview-places.svg`, and terrain/population/river previews. Native captures and
final executed verification outcomes are recorded in the map-generation README.

### Files changed for V3

Existing uncommitted candidate work was preserved. This V3 milestone changes:

- `README.md`
- `map-generation/README.md`
- `docs/northern-italy-v3.md`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/overview.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/geographic_labels.rs`
- `crates/ech_app/src/macro_overview_probe.rs`
- `crates/ech_core/src/lib.rs`
- `crates/ech_core/src/imported_map_v2.rs`
- `crates/ech_core/src/candidate_data.rs`
- `crates/ech_core/src/candidate_places.rs`
- `crates/ech_core/src/candidate_urban.rs`
- `map-generation/ech_mapgen/candidate_build.py`
- `map-generation/ech_mapgen/candidate_terrain.py`
- `map-generation/ech_mapgen/candidate_places.py`
- `map-generation/ech_mapgen/urban_comparison.py`
- `map-generation/northern-italy/v3.json`
- `map-generation/northern-italy/urban-policy-preview.json`
- `map-generation/tests/test_candidate_places.py`
- `map-generation/tests/test_candidate_urban_comparison.py`
- `map-generation/tests/test_v3_build.py`
- `map-generation/tests/test_v3_orchestration.py`
- `tools/validate_northern_italy.py`

Generated maps, captures, scratch policies and reports stay ignored. Root
`AGENTS.md`, raw data, downloaded receipts/catalogue, checked-in map assets,
dependency manifests/lockfile and simulation code were not changed for V3.
No commit, push, reset, cache deletion or dependency installation was performed.
