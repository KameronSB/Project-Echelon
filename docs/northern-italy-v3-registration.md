# Northern Italy V3 geographic registration repair

Iteration 8 · 1 October 2026 · Project Echelon

## Result and proven causes

The east–west reversal originated in the shared Bevy ground-plane conversion,
not Python place assignment or the camera's yaw. Source north became `+X` and
source east became `-Z`; the ordinary Italy camera shows `+X` upward and `+Z`
rightward. Every geographic layer therefore had the wrong handedness. Rotating
the above-ground camera retained that handedness. True top-down captures proved
the same reversal without perspective or tilt ambiguity.

The repair is in `crates/ech_app/src/map_layout.rs`:

```text
old: X = 1.5 q; Z =  sqrt(3) (r + q/2)
new: X = 1.5 q; Z = -sqrt(3) (r + q/2)
```

The shared fractional conversion now also serves exact frontline endpoints.
Picking's inverse changes with it. Terrain, units, rivers, routes, battle
overlays, territorial boundaries, macro geometry and frontlines remain aligned.
Regular hex meshes retain their original winding and positive entity scales.
Camera behavior and authoritative coordinates are unchanged. The shared repair
also changes the presentation orientation of Original, V2 and the first candidate.

A separate defect affected lake text anchors. Correctly identified Como, Orta
and Varese used maximum-water-fraction cell centres that fell outside the actual
named water. The lake exporter now takes an interior representative point of
`clipped_named_water ∩ existing_anchor_cell`. Eight records receive
`anchor_lonlat` and `anchor_policy: lake_interior_point`. Their anchor cell IDs,
member IDs and fractions are unchanged. No lake polygon or name was reassigned.

## Independent evidence

The source audit reads the frozen `cities500.zip` records by GeoNames ID and
requires feature class `P`. It independently evaluates spherical Mercator
equations and analytic hex containment, rather than relying on a forward/inverse
round trip. All 3,775 settlement assignments match the cached export. All 25
city label records are unchanged. Maximum geographic projection disagreement
is 1.87 × 10⁻⁹ projected metres.

| Settlement ID | Source lon, lat | Projected east, north (m) | Containing cell | Runtime q,r |
|---|---|---|---|---|
| Turin 3165524 | 7.68682, 45.07049 | 549414.075, 3616535.541 | 9614413 | 2,22 |
| Milan 3173435 | 9.18951, 45.46427 | 656818.572, 3656526.379 | 9654050 | 10,-3 |
| Bergamo 3182164 | 9.66721, 45.69601 | 690962.093, 3680191.689 | 9678817 | 15,-12 |
| Brescia 3181554 | 10.21472, 45.53558 | 730095.272, 3663798.168 | 9663968 | 12,-18 |

All four points are inside their assigned geographic hexes. Deliberate
cell-centre offsets remain 2568.30, 1802.39, 2904.09 and 48.22 projected metres,
respectively. This existing city presentation policy is separate from source
identity and urban membership. The source points remain in `candidate-data.json`
and in the runtime audit; no city was moved to a denser urban cell.

For the same native north-up top-down view (logical viewport 1920×1080):

| Place | World X | World Z before → after | Screen X before → after | Screen Y |
|---|---:|---:|---:|---:|
| Turin | 3.0 | 39.83717 → -39.83717 | 1674.23 → 245.77 | 775.64 |
| Milan | 15.0 | 3.46410 → -3.46410 | 960.00 → 960.00 | 540.00 |
| Bergamo | 22.5 | -7.79423 → 7.79423 | 738.93 → 1181.07 | 392.73 |
| Brescia | 18.0 | -20.78461 → 20.78461 | 483.84 → 1436.16 | 481.09 |

World height is retained and recorded in the full audit. The diagnostic text
offset stays `(+6,+6)` logical pixels, without decluttering or edge clamping.
Thus the screen reversal occurs before text layout. One world unit east changed
from -19.63635 to +19.63635 screen pixels; north remains upward. All six before
camera determinants show reflected registration, and all six after determinants
show correct registration, including a rotated view.

The eight lake identities are GSHHG 2.3.7 L2 IDs `180929` (Garda), `181241`
(Maggiore), `181583` (Como), `182755` (Lugano), `182982` (Iseo), `184595`
(Orta), `184839` (Idro) and `184987` (Varese). The frozen polygon/evidence-point
audit verifies each identity, island exclusion and clipping. All new anchors
are strictly inside the named water and their unchanged anchor cells.

## Coordinate and identity checks

- Source input is `(longitude, latitude)` with `always_xy=True`. Rust's
  independent Mercator validation agrees with Python cell assignment.
- Global odd-row lattice columns increase east, rows increase north. Cell centres
  use the full-map origin once. The imported local origin is row 1939, column 2604.
- Grid side remains 2999.952005118635 projected metres, the existing nominal
  3 km-side lattice; it is not 3 km centre spacing. Runtime `HEX_SIDE` remains 1.
- Global centres, negative coordinates, exact boundary ties and crop rejection
  are tested. Boundary settlement ties use the lowest stable global cell ID.
  Off-domain Verona and Venice are rejected, without nearest-edge assignment.
- Source records, exported cells and names join by stable IDs. Reordering,
  filtering, aliases and urban classification changes do not relocate anchors.
- Raster geometry, terrain and river products remain byte-identical. Their raw
  coordinates align with the independent source preview. The defect starts at
  the shared 3D embedding, not raster row/column order, scale or recentering.
- Camera yaw, world/global positions, positive transforms, logical/physical UI
  scaling, screen Y and final offsets were checked separately. After capture,
  maximum UI projection discrepancy is 0.000063 pixels and actual text rectangle
  rounding is at most 0.61 logical pixels.
- Across six views, all 33 cached place identities retain their world anchors and
  entity bindings. Normal layout is capped at 24 labels from at most 128 cached
  places, with at most 72 logical pixels of label-centre displacement. Lower
  priority labels are hidden when no bounded placement fits. Geographic work
  occurs offline or at load time; runtime layout does not scan map hexes or GIS.

## Loaded assets, hashes and scope

The app loads external files from
`E:\Project-Echelon\map-generation\output\northern-italy-v3`.
`ImportedMap::load` reads the binary and sidecars directly. There is no embedded
V3 fallback or generated runtime cache. Each new session loads a fresh immutable
snapshot. The native log prints the resolved directory and manifest-declared
hashes; the independent Python audit recomputes the actual SHA-256 values.

| Artifact | Before | After |
|---|---|---|
| Canonical package | `050b5c90bd720ddcdbe04317534b267075086d1c95890c5b518daf6d6a13d8c9` | `66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33` |
| Map binary | `3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c` | unchanged |
| Places sidecar | `3ad157e64be6fc4c43cdac903fcea09315f7fcdaee0cb164232b9c5601317575` | `a4067217cbdc2758aa74af46c0a7aba4ea56d995ef5ea8dc562b742ca7435ce6` |
| Population/settlements | `81b750f761476cb5a2b0fc29dc12c80ba44966e37656e6230ca04f59a02d7cb9` | unchanged |
| Canonical rivers | `6bcf94484968012247e00f3a13ad7a5a046e9d52d364e4f1606c267b8e4e61e5` | unchanged |
| Macro membership | `62bcb056cea634714169f8bfbb2d2d31c97949b67d43b2786b4c9abe3d7de78f` | unchanged |

Only two fields were added to eight lake records. Changed package files are the
places sidecar, place preview, code-provenance sidecar, completion manifest and
validation reports. Grid/terrain binary, metadata, CSV/GeoJSON, terrain metrics,
urban observations/rules/comparison, population, river topology and geographic
river diagnostics are byte-identical. Source hashes are unchanged. The loaded
2,230 cells and 16 actual macro parents remain intact. No simulation code,
dependency version, raw source, population policy or urban threshold changed.

The code hash participates in lake-cache identity, so old centre-only records
cannot silently satisfy the new lake processing cache. Reclassification reused
cached terrain/population/rivers and recomputed only the affected lake/place
derivation and necessary packaging. It took 65.11 seconds. The old generation
is retained at `map-generation/output/northern-italy-v3-before-registration`.
Final preflight reported 850,228,069 workspace bytes and 72,216,834,048 free bytes,
within the unchanged 2 GB workspace cap and 22 GB free-space floor.

## Evidence files and screenshots

Under `map-generation/reports/v3-geographic-labels/`:

- `source-audit.json/.csv`: all 25 cities and eight lakes, source coordinates,
  projected points, containment, IDs and deliberate anchor displacement.
- `runtime-source-audit.json/.csv`: 198 after rows joined through the actual Rust
  record, world point, camera projection, UI rectangle/offset and visibility.
- `before/runtime-source-audit.json/.csv`: equivalent 198-row before trace.
- `source-audit-before.json/.csv` and `layer-hash-comparison.json`: precise field
  and byte-level preservation evidence.
- `raw-source-preview.svg/.png`: conventional north-up/east-right preview using
  frozen GeoNames points and named GSHHG water polygons.
- `registration-before.log`, `registration-after.log`,
  `lake-regression-before.txt`, `python-tests.txt`, `cargo-test-workspace.log`.

Native PNG/PPM captures and JSON records are in
`map-generation/output/northern-italy-v3/registration/{before,after}/`:

1. `01-ordinary-normal`: bounded normal label layout.
2. `02-ordinary-anchors`: fixed markers, no collision avoidance or edge clamp.
3. `03-north-up-topdown`: independent camera-orientation check.
4. `04-zoom-pan-resize-scale`: zoom, pan, 1600×900 window and UI scale 1.25.
5. `05-rotated-anchors`: rotated ordinary camera.
6. `06-ordinary-restored`: normal view/layout restored.

Each final `verification.json` confirms six completed screenshots, two real
hover/click checks, unchanged authoritative simulation and an empty command
queue. Native screen rays also select each tested displayed control cell. An
initial diagnostic click on Milan was correctly blocked by a Battalion counter;
the probe was corrected to click unobscured Bergamo on press/release. Existing
unit/battle UI blocking was preserved. Ordinary and top-down captures were visually
checked against the raw-source preview. PNG conversion is lossless; SVG raster preview
uses existing System.Drawing geometry rendering with GDI+ text metrics.

## Executed verification

All commands used the existing native Cargo cache and root Python environment;
Cargo networking was disabled. No packages or sources were downloaded.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check $includedFiles` (resolved below) | Passed, 29 files |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | Passed: app 461, core 70, mapgen CLI 2, sim 603 |
| `cargo test -p ech_app geographic_registration -- --nocapture` | Failed before repair; 2 passed after |
| `cargo test -p ech_app map_layout -- --nocapture` | 10 passed |
| `cargo test -p ech_app camera::tests -- --nocapture` | 20 passed |
| `cargo test -p ech_app frontline -- --nocapture` | 87 passed |
| `cargo test -p ech_app picking -- --nocapture` | 8 passed |
| `cargo test -p ech_app rivers -- --nocapture` | 2 passed |
| `cargo test -p ech_core candidate_places -- --nocapture` | 6 passed |
| `cargo test -p ech_app macro -- --nocapture` | 13 passed |
| `cargo test -p ech_app overview -- --nocapture` | 8 passed |
| `.\.venv\Scripts\python.exe -m unittest discover -s map-generation/tests -q` | 118 passed |
| `cargo run -p ech_mapgen -- validate assets/scenarios/northern_italy` | Passed |
| `cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-candidate` | Passed |
| `cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3` | Passed |
| `git diff --check` | Passed; line-ending notices only |

The existing `ECH_SCENARIO_PROBE=1; cargo run -p ech_app` native probe also
passed Original → V2 → fresh Original loading, overview, deployment and reset.
The existing `ECH_OVERVIEW_CAPTURE=1` V3 probe passed automatic close/overview/
close transitions, idle caching, terrain-only display, selected Milan/Garda,
inspector fit, unchanged simulation and an empty command queue. Its ordinary
captures (without the geographic marker overlay) are in
`map-generation/output/northern-italy-v3/captures/`; close, dense overview and
named-lake images were visually inspected. The executed commands were:

```powershell
$env:ECH_OVERVIEW_CAPTURE = '1'
cargo run -p ech_app -- --scenario=italy-v3
Remove-Item Env:ECH_OVERVIEW_CAPTURE
.\.venv\Scripts\python.exe map-generation/render_geographic_captures.py map-generation/output/northern-italy-v3/captures
```

The direct include-file formatting check used:

```powershell
$includeOwners = rg -l 'include!\(' crates -g '*.rs'
$includedFiles = foreach ($owner in $includeOwners) {
    $sourceText = Get-Content -LiteralPath $owner -Raw
    foreach ($match in [regex]::Matches($sourceText, 'include!\("([^"]+)"\)')) {
        Join-Path (Split-Path -Parent $owner) $match.Groups[1].Value
    }
}
rustfmt --edition 2024 --check $includedFiles
```

The following native commands passed for both values of `ECH_GEOGRAPHIC_CAPTURE`
at their respective code/data states:

```powershell
$env:ECH_GEOGRAPHIC_CAPTURE = 'after' # originally 'before' prior to repair
cargo run -p ech_app -- --scenario=italy-v3
Remove-Item Env:ECH_GEOGRAPHIC_CAPTURE
```

The original failed independent registration and narrow-lake tests are retained.
A new loader test initially compared JSON floating-point round trips bitwise;
it now uses a 1e-12 degree tolerance and passes. The final verification results
above include those corrected tests.

## Open or rebuild

The corrected default output is already published. Open it from the repository:

```powershell
cargo run -p ech_app -- --scenario=italy-v3
```

To reproduce derived records from frozen cached inputs, use a new output name
if an existing different generation must be kept:

```powershell
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py preflight --variant v3
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py reclassify --variant v3 --output map-generation/output/northern-italy-v3-registration
.\.venv\Scripts\python.exe map-generation/build_northern_italy_candidate.py validate --variant v3 --output map-generation/output/northern-italy-v3-registration
cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3-registration
cargo run -p ech_app -- --scenario=italy-v3 --v3-preview=map-generation/output/northern-italy-v3-registration
```

Those Python build/validate commands were executed before promotion of that
directory to the default path. A repeated build with identical inputs checks
canonical identity; a different existing output is preserved in staging.
Close and relaunch to reload files; changing them does not mutate an active
session. `before` is an output label for the diagnostic, not a switch that
restores old transforms. Keep the recorded before evidence.

To reproduce the audit and readable captures:

```powershell
.\.venv\Scripts\python.exe map-generation/render_geographic_captures.py
.\.venv\Scripts\python.exe map-generation/audit_v3_geographic_places.py --runtime-directory map-generation/output/northern-italy-v3/registration/after --compare-before map-generation/reports/v3-geographic-labels/source-audit-before.json
# Optional existing-Windows rendering helper used for visual inspection:
powershell -NoProfile -ExecutionPolicy Bypass -File map-generation/reports/v3-geographic-labels/render-source-preview.ps1
```

## Changed source files for this milestone

Pre-existing uncommitted V3/candidate work was preserved. These are this
milestone's source/document changes, in addition to the generated evidence above:

| File | Change |
|---|---|
| `crates/ech_app/src/map_layout.rs` | Shared conversion/inverse/corners; independent grid tests |
| `crates/ech_app/src/frontline.rs` | Use shared exact-corner conversion |
| `crates/ech_app/src/camera.rs` | Independent rotation/pan/handedness tests |
| `crates/ech_app/src/geographic_labels.rs` | Stable-ID entities, lake points, bounded layout, diagnostic traces/tests |
| `crates/ech_app/src/geographic_probe.rs` | Opt-in native captures and interaction/state assertions |
| `crates/ech_app/src/main.rs` | Register opt-in probe |
| `crates/ech_app/src/session.rs` | Log resolved external V3 generation |
| `crates/ech_core/src/imported_map.rs` | Coordinate documentation only |
| `crates/ech_core/src/candidate_places.rs` | Retain/validate optional interior anchors and identity tests |
| `map-generation/ech_mapgen/candidate_places.py` | Interior lake export and place preview, adapter 0.2.0 |
| `map-generation/tests/test_candidate_places.py` | Lake identity, interior, multipart and ordering regressions |
| `map-generation/tests/test_geographic_registration.py` | Independent controls, crop, negative/boundary and identity tests |
| `map-generation/audit_v3_geographic_places.py` | Frozen-source and actual runtime registration audit |
| `map-generation/render_geographic_captures.py` | Dependency-free lossless PNG conversion |
| `map-generation/README.md` | Current iteration, commands and history entry |
| `docs/northern-italy-v3.md` | Proven conventions, repaired behavior and workflow |
| `docs/northern-italy-v3-registration.md` | This report |

## Remaining limits

City labels still deliberately anchor to their containing hex centre, with the
source-point displacement reported above. Lakes use geographic interior points,
but terrain remains the existing whole-hex classification, so small lake portions
can occur in land-classified shore cells. Runtime has no lake polygons; exact
water containment is an offline validation responsibility. Old sidecars without
interior anchor fields retain the legacy centre policy.

Normal labels can be hidden by UI panels, unit counters, screen bounds or the
bounded label budget. For example, Turin is behind the left panel at the
matching comparison framing; the fixed-anchor diagnostic and numeric audit show
its correct position. Diagnostic labels intentionally overlap panels and other
labels. This is not the normal layout policy. Existing 66 unresolved optional
river sides and the experimental urban preset are unchanged. No commit was made.
