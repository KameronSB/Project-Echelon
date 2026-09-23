# Northern Italy V2 import

Northern Italy in the existing menu now uses the supplied `northern_italy_v2`
export. Original Test Scenario, the paused startup/menu lifecycle, local battle,
commands, combat and reserve planners remain in place. No dependencies were
changed, no source datasets were modified, no GIS pipeline was run, and no commit
was made. The earlier uncommitted implementation was continued in place.

## Launch and controls

From `E:\Project-Echelon`:

```powershell
cargo run -p ech_app --locked
```

Choose **Northern Italy - Experimental**. Direct launch:

```powershell
cargo run -p ech_app --locked -- --scenario=italy
cargo run -p ech_app --locked -- --scenario=original
```

Games start paused. Existing clock, selection, order, frontline and reserve
controls apply. **Macro overview** changes only presentation; **Return to Menu**
or Escape asks to discard the current battle. The compact legend and ordinary
hex inspector show hybrid terrain, exact source elevation/range, measured cover
fractions, gameplay landform, and the selected stored macro's lattice identity,
complete/partial membership and ownership summary.

## Imported data and validation

The actual `E:/NorthernItaly/map_v2/binary.py` writer and supplied
`echmap_v2_reader.rs` were inspected. V2 is **ECHMAP02**, not the previous format:
264-byte header, 168-byte micro records, 32-byte macro records and a local-index
membership table. Runtime validates sizes/counts/exact length, IDs, ordering,
bounds, finite measurements, projection, crop, quantization, component enums,
terrain composition, metadata, sidecars and stored macro geometry. Sparse global
IDs never index a global-sized vector. V1 decoding remains available.

The supplied footprint contains 2,230 microhexes, 6,502 reciprocal neighbour
pairs and 376 crop-facing edges. Six required terrain assets are byte-identical
to the V2 export; metadata and attribution are intact. The independent Python
audit checks all binary/CSV/GeoJSON attributes, micro vertices, macro boundaries,
classification and all nine supplied build-completion checksums. Full CSV,
micro GeoJSON, build reports and raw GIS data are not runtime assets.

The pointy-top odd-row, south-origin source lattice is still rotated into
Echelon's flat-top XZ plane: north is +X and east is -Z. Local row/column origin
is (1939,2604), with `q=row-1939` and
`r=-col-ceil(row/2)+2604+ceil(1939/2)`. Camera startup makes north screen-up.
The projected side is 2999.952005 m, distinct from centre spacing. The map uses
one world unit per hex side and the existing vertical scale/10 m elevation
quantization; the inspector retains original floating-point measurements.

V2's radius-eight macro lattice has **16 parents**: four complete with 217
children and twelve partial with 23-175. Its explicit member tables and exact
union boundaries replace V1's coarse regular macros. These are imported
presentation regions; Echelon's native 61-cell macro rules are not changed.
Microhexes still govern units, movement, ownership and combat.

## Hybrid terrain

The original fractions and all components are retained: landform, natural
cover, urban intensity, special surface, display terrain ID and settlement
boundary uncertainty. All 20 catalogue classes have distinct material colours;
15 occur in this export. Cover families use different shades for plains, hills
and mountains, towns and cities are distinct, and open landform colours blend
with the measured cropland fraction in eight presentation bands. No connected
roads, railways, field boundaries or forest locations are inferred.

Source classification is preserved, including Water > Snow/Ice > City > Town >
natural cover plus landform precedence. Water uses >=60% total area; snow >=50%
non-water area; natural cover prioritises wetland >=20%, forest >=30%, bare >=50%
of non-water area. Towns require >=10% built-up non-water area; cities require
>=35% and a connected component of at least two qualifying cells. The source
landform heuristic uses relief OR mean elevation: mountains 500/1200 m, hills
180/450 m. **No supplied cell qualifies for mountains or hills on altitude alone.**
Gameplay uses relief-only 180/500 m thresholds and the existing Plains/Hills/
Mountains rules; Water-class tiles are impassable. Hybrid covers and urban
intensity do not introduce new combat or movement modifiers.

## Rivers

V2 itself contains inherited **presence summaries**, not fitted river geometry.
The optional layer therefore reuses existing fitted edges from
`E:/NorthernItaly/generated/northern_italy/rivers/northern_italy.rivers.json`.
V2's recorded original-map SHA-256 matches that export's identity. Packaging
verifies the unchanged full active-ID set and lattice, then copies only existing
edges touching the crop and their corners/referenced evidence; it performs no
fitting, exporter rebuild or GIS regeneration.

There are **1,042 displayed edges**: 992 between two active cells and 50 at the
crop boundary. Runtime validates identity, grid dimensions/scale, the exact
active-ID set, reciprocal neighbour sides, unique edge IDs, corner positions
and flags. Geometry runs between the **two shared hex corners**, never through
tile centres. A constant cyan stroke is symbolic, not a measured width. Joined
corner heights clear the highest adjoining raised tile. Missing or invalid
river assets produce an unavailable-overlay notice/log warning and do not
block terrain play. Returning to the menu removes the overlay with the session.

The fitted source is incomplete and experimental: 621 displayed edges retain
`needs_review`; 1,013 widths and all displayed depths are unknown. Of 12,709
source reaches, 11,667 were unmapped by the existing exporter. These limitations,
raw evidence and attribution are retained in the packaged JSON. Crossings
remain unknown, `movement_ready=false`, and rivers have **no crossing or other
simulation effects**. Terrain/water fractions and river edge strokes represent
different source measurements, so a water-dominated hex can also touch a river.

Modern ESA WorldCover 2021, Copernicus DSM and OpenStreetMap/Geofabrik data are
not verified 1935 terrain. Historical urban/infrastructure correction, slope,
ruggedness, water depth, full river-network coverage and gameplay crossings are
outside this import.

## Changed files for this V2 update

The pre-existing V1 session/simulation changes remain uncommitted. This update
changes or adds only:

- `README.md`, `docs/northern-italy-v2.md`.
- `crates/ech_core/src/lib.rs`, `imported_map.rs`, `imported_map_v2.rs`,
  `imported_rivers.rs`.
- `crates/ech_app/src/main.rs`, `terrain.rs`, `rivers.rs`, `overview.rs`,
  `selection.rs`, `session.rs`.
- `tools/validate_northern_italy.py`, `tools/package_northern_italy_rivers.py`.
- `assets/scenarios/northern_italy/README.md`, `northern_italy.echmap`,
  `northern_italy_metadata.json`, `northern_italy_macrohexes.geojson`,
  `macro_membership.json`, `terrain_catalogue.json`, `terrain_rules_used.json`,
  `rivers.json`.
- `artifacts/northern-italy-v2/01-menu.png`, `02-original.png`,
  `03-returned-menu.png`, `04-italy-local.png`, `05-italy-overview.png`,
  `06-italy-deployed.png`, `07-original-fresh.png`,
  `08-italy-regional-overview.png`, `native-probe.log`, `native-overview.log`,
  `workspace-tests.log`, `verification.txt`.

## Verification

All required checks passed on 23 September 2026 with the existing lockfile:

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-targets --locked
```

The complete test run passed **1,058 tests**: app 401, core 53, simulation 603,
map-generation CLI 1. All 29 Rust files referenced by `include!` also passed
`rustfmt --edition 2024 --check`; `git diff --check` passed.

Focused checks during development:

```powershell
cargo test -p ech_core --locked imported_map -- --nocapture
cargo test -p ech_core --locked imported_rivers
cargo test -p ech_app --locked rivers
cargo test -p ech_sim --locked northern_italy_tests
python tools/validate_northern_italy.py E:\NorthernItaly\generated\northern_italy_v2 --runtime assets/scenarios/northern_italy
python tools/validate_northern_italy.py E:\NorthernItaly\generated\northern_italy
```

These cover corrupted/truncated terrain, missing or incompatible sidecars,
V1 compatibility, sparse counts, reciprocal adjacency, exact quantization,
hybrid classification, complete/partial membership, selected-hex picking,
missing/invalid optional rivers, shared-edge geometry, ordinary frontline
movement, reserve staging, and attack followed by retreat/capture. Existing
session tests verify menu/loading gating, recoverable asset errors and fresh
reloads. River/source packaging was performed once with:

```powershell
python tools/package_northern_italy_rivers.py E:\NorthernItaly\generated\northern_italy\rivers E:\NorthernItaly\generated\northern_italy_v2 assets/scenarios/northern_italy/rivers.json
```

Two native-rendered verification cycles exited successfully:

```powershell
$env:ECH_SCENARIO_PROBE = '1'
cargo run -p ech_app --locked
Remove-Item Env:ECH_SCENARIO_PROBE
```

The probe drives production menu button handlers with synthetic Bevy
interactions. It verifies Menu -> Original -> Menu -> Italy -> Menu -> Original,
paused/tick-zero starts, cleared orders/selection, exact fresh Original state,
unchanged Italy simulation across the overview toggle, 1,042 loaded river edges,
one river mesh in Italy and none after returning to Original. It advances the
existing simulation 400 ticks to check a local deployment. These are native
application/probe checks, not claims of manual desktop clicks.

Actual renderer captures were inspected for the opaque menu, V2 map, boundary
rivers, hybrid/elevation inspector, regional macro overview and a local defence
with four covered frontline positions and two available reserves. The second
run verifies the final wider regional overview; `08-italy-regional-overview.png`
is that final capture. `05-italy-overview.png` records the earlier closer view.
No simulation outcome or unit location changes when toggling the overview.

See [native menu](../artifacts/northern-italy-v2/01-menu.png),
[final macro overview](../artifacts/northern-italy-v2/08-italy-regional-overview.png),
[local deployment](../artifacts/northern-italy-v2/06-italy-deployed.png), and the
[full test log](../artifacts/northern-italy-v2/workspace-tests.log).
