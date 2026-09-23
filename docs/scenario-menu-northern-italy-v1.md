# Scenario Menu + Northern Italy Import V1

The application now starts in a clean, opaque scenario menu. Original Test Scenario
and Northern Italy - Experimental each create a fresh paused session. Return to
Menu / Esc opens an explicit discard confirmation. Loading shows a message for
at least two frames; failures return to the menu with a reason and retry guidance.
There is no fallback from a failed Italy load to the synthetic scenario.

## Launch and controls

Run from the repository root (PowerShell):

```powershell
Set-Location E:\Project-Echelon
cargo run -p ech_app --locked
```

Direct launches:

```powershell
cargo run -p ech_app --locked -- --scenario=original
cargo run -p ech_app --locked -- --scenario=italy
```

Existing `ECH_BATTLE_DEMO` and explicit `ECH_*_PROBE` launches retain their original
synthetic startup. Standalone headless plugins retain ordinary Startup behaviour.
Do not leave a legacy probe environment variable set when testing the normal menu.

Select Italy, resume with the existing clock controls / Space, and allow the local
1st Divisions to deploy. Selecting their blue frontline opens the existing defence
and frontline inspectors, including reserve and coverage status. Other Divisions,
independent Regiments and Brigades remain available in the existing OOB for manual
orders or explicit command organisation. Use the existing attack tool for a local
attack; there is no scripted victory, automatic global battle plan or new AI.

Use Macro overview / Return to micro view to show stored-parent boundaries and
change camera scale. It preserves units, orders, selection and authoritative state.
Click a hex to show raw mean elevation in metres, dominant cover, relief, existing
terrain rule class, parent ID, active child count, parent mean elevation and Side A
ownership count. The compact legend/readout yields to the existing frontline
inspector while a frontline is selected. The default Italy camera faces north;
normal camera rotation remains available.

## Input provenance and validation

The requested `imports/northern_italy/` path did not exist. The supplied outputs
were found under `E:/NorthernItaly/generated/northern_italy/`; these sources were
only read. The existing reference loader and the actual streaming writer's
`write_binary` were inspected. Their actual format supersedes the older README:
116-byte header, 32-byte little-endian records, 2,230 active cells, 165 parents,
4,952 global columns, 2,814 global rows, and a macro side multiplier of four.
The global IDs are roughly 9.5 million; no global-grid vector is allocated.

The runtime package contains only the unchanged binary (71,476 bytes), unchanged
metadata and supplied macro GeoJSON. All runtime lookups are project-relative;
absolute paths in the original metadata are provenance strings only. No compiler,
raster, CSV, micro GeoJSON or river dataset is needed at runtime. `Cargo.lock` is
unchanged. The already locked `serde_json` dependency moved from ech_core test-only
to runtime use to validate metadata and macro geometry; no version was added or
upgraded, and core/simulation remain independent of Bevy.

The loader rejects invalid magic, version, header/record sizes, empty or mismatched
counts, trailing/truncated data, duplicate IDs, global bounds violations, invalid
projection values, cells outside the source regional crop, invalid elevation ranges
or relief, missing/duplicate/unused parents, and malformed or mismatched macro
geometry. Metadata projection and size fields must match the binary. Macro vertices
must match the declared projected grid within 2 cm; each child centre must be inside
its stored parent's supplied polygon (including shared-edge tolerance).

The independent read-only audit compares every binary attribute with CSV and micro
GeoJSON, checks all micro and macro centres and vertices, IDs and parent containment:

```powershell
python tools/validate_northern_italy.py E:/NorthernItaly/generated/northern_italy
```

The default argument is `imports/northern_italy` when the sources are placed there.
This script uses only Python's standard library and does not regenerate GIS.

## Coordinates and terrain

Source hexes are pointy-top, odd-row-offset, with rows increasing northwards from
the southern Mercator origin. Local origin is source row 1939, column 2604, near the
chosen contact sector. The exact integer adaptation to Echelon's flat-top coordinates is:

```text
q = row - 1939
r = -col - ceil(row/2) + 2604 + ceil(1939/2)
```

This rotates the source into the existing XZ layout: north = +X, east = -Z.
It preserves reciprocal six-neighbour adjacency, negative local coordinates and
cropped absence. The source projected side is 2,999.952005 m; centre spacings are
sqrt(3) times that side east/west and 1.5 times the side north/south. Physical side
at the regional centre is 3,285.704877 m per the metadata. Hex side and centre
spacing are never treated as interchangeable. Existing game distances remain in
microhexes; this V1 does not retune the simulation for Mercator scale variation.

All eight raw 0-255 cover fractions, mean/min/max elevation, relief, infrastructure
presence classes and flags remain available in `ImportedCell`. Colour uses the
largest fraction; ties prefer stored order: built-up, farmland, forest, grass/shrub,
wetland, water, bare, snow. All-zero cover displays as bare. The supplied data has
no wetland-dominant cell; the classification/material is supported and tested.

Gameplay reuses existing Plains/Hills/Mountains categories: relief below 300 m is
Plains, 300-899 m Hills, and at least 900 m Mountains. Mean altitude alone never
creates Mountains. Water fraction at least 128/255 marks a cell non-traversable;
land cover otherwise adds no new movement/combat modifiers. Existing terrain entry,
ascent, capacity, ownership, combat and retreat rules are unchanged.

Fixed-point elevation is `mean_metres / 10` (integer truncation). One existing world
elevation unit represents 1,000 metres, with 10 m display-height quantisation; the
unmodified metre values remain in inspection/source attributes. Camera clearance
accommodates the imported maximum. This is a deliberately documented V1 mapping,
not a slope/road/mountain simulation redesign.

Infrastructure classes are presence flags, not networks. Roads, railways, crossings,
river widths, historical urbanisation, cover-specific combat bonuses and source
flag-based gameplay are unsupported. Nothing invents connected roads or railways.
Rivers were deferred; no river asset is loaded and there are no crossing effects.

## Macro overview and scenario

Membership uses stored IDs, never Echelon's synthetic 61-cell macro partition.
Parents have 1-18 active children; the area ratio 16 is not an exact child count.
Gold overview boundaries follow the active microcell membership footprints,
including the crop perimeter, rather than pretending that the two tessellations
are perfectly nested. Summaries aggregate actual active children. Microcells remain
the sole authority for movement, combat and ownership.

The fictional ownership split assigns q <= 0 to Side A (south), q > 0 to Side B
(north). Each side's 1st Division receives the same connected seven-edge local
contact sector through `CreateDefensiveFrontLineOrder`, with existing standard
defence/reserve behaviour. The other existing formations have legal, distinct rear
placements near the sector, with HQ and reserve room. No force is assigned the
whole regional boundary. Geography never stores scenario ownership or deployment.

The import is explicitly modern-source experimental terrain, not verified 1935.
The existing simulation calendar is retained; its displayed 1935 date does not
imply historical terrain validation. Source attribution and metadata are packaged
beside the binary, and compact source credits appear in the legend.

## Lifecycle and verification

A small session registration adapter routes existing startup systems through a
repeatable SessionSetup schedule and gates game systems during Menu/Loading and
confirmation. Session resources register deterministic reset/removal callbacks.
Discard removes visual roots and descendants while preserving the window, menu
and engine resources; setup-only asset handles and caches are released. Selection,
orders, clock control, simulation, OOB caches and other client presentation state
are reset before another scenario starts. Shared pointer capture and input clearing
consume transition clicks. The game camera is explicitly the default UI camera.

Focused checks cover loader corruption/missing files, cover mapping, sparse counts,
macro geometry/membership, all imported centre picks and adjacent crop absence,
fresh session cycles, error recovery, menu/loading system gating, local deployment,
reserve staging, and ordinary four-battalion attack/combat/retreat/capture.

Native screenshot probe (production scenario/menu handlers with synthetic Bevy
button interactions; no OS-driven clicks):

```powershell
$env:ECH_SCENARIO_PROBE = "1"
cargo run -p ech_app --locked
Remove-Item Env:ECH_SCENARIO_PROBE
```

The probe checks Original -> Menu -> Italy -> Menu -> Original, fresh paused clocks,
empty command queues and selection reset. It asserts exact GameState equality across
the macro toggle, advances 400 actual ticks for deployment, saves renderer screenshots
in `target/scenario-menu/`, and exits. Native screenshots were visually inspected;
they are distinct from headless tests. The desktop Computer Use helper was unavailable
(pipe missing after recovery), so manual pointer clicking was not claimed.

Final results: 1,049 tests passed (399 ech_app, 46 ech_core, 603 ech_sim, one
mapgen CLI test). `cargo fmt --all -- --check`, `cargo check --workspace --all-targets --locked`,
`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, and
`cargo test --workspace --all-targets --locked` passed. All 29 include!-loaded Rust
files passed direct `rustfmt --edition 2024 --check`. `git diff --check` passed.
The native scenario cycle and existing coherent-reserve probe both exited 0.
The actual streaming writer's SHA-256 also matches the compiler hash in metadata.

The [verification log](../artifacts/scenario-menu/verification.txt) records exact
commands and results. Retained native captures:

- [Menu](../artifacts/scenario-menu/01-menu.png)
- [Original scenario](../artifacts/scenario-menu/02-original.png)
- [Returned menu](../artifacts/scenario-menu/03-returned-menu.png)
- [Italy local sector](../artifacts/scenario-menu/04-italy-local.png)
- [Macro overview and selected parent summary](../artifacts/scenario-menu/05-italy-overview.png)
- [Local deployment and reserves](../artifacts/scenario-menu/06-italy-deployed.png)
- [Fresh original scenario](../artifacts/scenario-menu/07-original-fresh.png)

Initial compile/test/visual failures were corrected before delivery: resource/entity
cleanup boundaries, default UI camera routing, a test that had retained frontline
automation while staging combat, test-relative asset paths, small text/layout issues
and Clippy findings. No commits, Git resets, dependency upgrades or GIS regeneration
were performed. The initial working tree was clean.

## Changed files

Most existing presentation modules only changed their registration to use the shared
session schedule/reset mechanism. The loader is in ech_core; scenario assembly and
battle tests are in ech_sim; menu, terrain colours, overview and inspection remain
in ech_app. Source datasets and existing mapgen reference files are unchanged.


- `README.md`
- `artifacts/scenario-menu/01-menu.png`
- `artifacts/scenario-menu/02-original.png`
- `artifacts/scenario-menu/03-returned-menu.png`
- `artifacts/scenario-menu/04-italy-local.png`
- `artifacts/scenario-menu/05-italy-overview.png`
- `artifacts/scenario-menu/06-italy-deployed.png`
- `artifacts/scenario-menu/07-original-fresh.png`
- `artifacts/scenario-menu/native-probe.log`
- `artifacts/scenario-menu/verification.txt`
- `assets/scenarios/northern_italy/README.md`
- `assets/scenarios/northern_italy/northern_italy.echmap`
- `assets/scenarios/northern_italy/northern_italy_macrohexes.geojson`
- `assets/scenarios/northern_italy/northern_italy_metadata.json`
- `crates/ech_app/src/battle_probe.rs`
- `crates/ech_app/src/camera.rs`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/combat.rs`
- `crates/ech_app/src/command_cards.rs`
- `crates/ech_app/src/command_lines.rs`
- `crates/ech_app/src/control_presentation.rs`
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/diagnostics.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/movement.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/oob_panel.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/overview.rs`
- `crates/ech_app/src/picking.rs`
- `crates/ech_app/src/reachability.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/simulation.rs`
- `crates/ech_app/src/terrain.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/ui_theme.rs`
- `crates/ech_app/src/units.rs`
- `crates/ech_core/Cargo.toml`
- `crates/ech_core/src/imported_map.rs`
- `crates/ech_core/src/lib.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/northern_italy_tests.rs`
- `crates/ech_sim/src/scenario.rs`
- `docs/scenario-menu-northern-italy-v1.md`
- `tools/validate_northern_italy.py`
