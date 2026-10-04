# Counter readability correction

Current HQ dimensions and shared-stack access are described in
[Command-input compatibility](command-input-compatibility-v1.md): common HQs
use 80 × 32 logical pixels, with extra width for longer labels. Measurements
below retain the earlier 104-pixel readability baseline.

The accepted artwork remains current. Interaction and operational aggregation
are now described in [inspector-first counters and macro totals](inspector-macro-totals-v1.md).
The captures and measurements below record the earlier readability milestone.

This milestone changes presentation in `ech_app` only. Existing uncommitted
counter and defensive-encounter work is preserved. No authoritative rules,
commands, encounter scripts, terrain, rivers, labels or macro membership change.
Bevy remains pinned to 0.19.0 and the workspace Rust minimum remains 1.95.

## Live rendering and appearance

Both tactical `units/micro_stacks.rs` and operational `macro_overview_ui.rs`
instantiate `counter_style::spawn_counter`. Physical HQs use the tactical path
at both zoom levels. The shared cached face image now supplies an opaque faction
body; transparent root backgrounds preserve the HQ silhouette. This is the
production widget, not a separate screenshot renderer.

Central settings are in `crates/ech_app/src/counter_style.rs`:

| Setting | Current value |
| --- | --- |
| Side A face | Blue `#2F6EA5` |
| Side B face | Red `#A83F43` |
| Main ink | Cream `#FFF8E7` |
| Tactical counter | 64 × 34 logical pixels |
| Operational presence | 88 × 38 logical pixels |
| Physical HQ | 104 × 36 logical pixels, including tab and staff |
| Stack spacing | 2 logical pixels; three collapsed combat rows |
| Readiness tracks | Two pixels high, with two pixels between tracks |
| Unselected leader threshold | More than 16 logical pixels from face to anchor |

Small A/B identifiers supplement faction colour. Selection adds brackets and
an outline; activity and command attachment never replace the faction body.
Original infantry and neutral mixed-type strokes are larger and stronger.
There are no copied textures, emoji, new simulation types or new dependencies.

Physical HQs display REG HQ, BDE HQ, DIV HQ, CORPS HQ, ARMY HQ or ARMY GP HQ
from their own `hq_formation_for_unit` record. Unsupported/unknown kinds display
HQ. The command tab and staff distinguish them from combat rectangles. HQs have
no combat-battalion count or commanded-force readiness bars. Their hover labels
their own physical statistics explicitly. Operational presence counters retain
their actual formation abbreviation and truthful local/total fraction.

The strength and organisation calculations are unchanged. Both tracks remain
visible at depleted readiness. Group hover starts with the cached group's type,
actual activity, exact strength/organisation percentages and effective parent
relationship; it no longer leads with a representative member's statistics.
Mixed effective parents and unknown denominators remain explicit. Ordinary
hover omits zero activity categories; detailed membership remains accessible.

Unselected 3D location pins and obsolete tiny stack digits are hidden. Selected
pins and leaders for displaced counters remain. Internal world anchors and
terrain picking are unchanged. Ordinary hex-grid rendering was not changed.

## Geometry, caching and interaction

`counter_size` supplies the same HQ dimensions to the widget and tactical
projection. Those projected rectangles also supply current-frame hit testing,
culling and operational counter blockers. Stable slots, exclusive activity
membership, overflow paging, faction visibility, zoom hysteresis and explicit
view overrides retain their existing behavior.

Counter content and hover summaries refresh on existing source invalidations.
Camera motion projects retained entries. The five-node widget and its image
handle are retained even when a pool slot changes between combat and HQ content.
Cached templates hold original artwork; selection/readiness updates modify the
existing face image. Presentation caches remain outside authoritative state.

## Run and reproduce

The evidence uses the existing local Northern Italy V3 package and the adequate
defensive encounter, paused at tick zero. It does not alter its forces.

```powershell
cargo build -p ech_app
cargo run -p ech_app -- --scenario=italy-v3-defence-adequate
```

Run the opt-in production capture route from the repository root:

```powershell
$env:ECH_COUNTER_READABILITY_CAPTURE = 'artifacts/counter-readability-v1/after'
& .\target\debug\ech_app.exe --scenario=italy-v3-defence-adequate
Remove-Item Env:ECH_COUNTER_READABILITY_CAPTURE
```

The route runs 1,360 paused frames. It fixes the camera focus at microhex
`(0,-3)`, uses orthographic scales 0.9 and 4.0, and selects UnitId 1001.
It captures tactical, operational, membership-browser, pan-return, resized and
terrain-only views. The normal window is 1920 × 1080 logical pixels at the
host's 150% display scaling. Configured UI scales are 1.0 and 1.25; the smaller
1280 × 800 window applies the existing responsive effective scale of 0.9375.

The specimen uses the actual `spawn_counter`/`CounterContent` widget for both
factions: singleton and grouped infantry, depleted readiness, normal/selected
states, all supported HQ labels, unknown HQ, local presence, mixed type and
overflow. These are labelled presentation fixtures without gameplay IDs or
commands. Their light, dark and urban backdrop swatches come from the existing
V3 terrain palette. The crowded map view is the real Piacenza frontline; this
paused scenario has no multi-occupant cell, so its local browser capture is a
real singleton. The grouped cases are explicitly identified fixtures.

## Visual evidence

| View | Before | After |
| --- | --- | --- |
| Tactical / crowded frontline | [Before](../artifacts/counter-readability-v1/before/01-tactical-ui100.png) | [After](../artifacts/counter-readability-v1/after/01-tactical-ui100.png) |
| Operational | [Before](../artifacts/counter-readability-v1/before/02-operational-ui100.png) | [After](../artifacts/counter-readability-v1/after/02-operational-ui100.png) |
| Production widget specimen | [Before](../artifacts/counter-readability-v1/before/09-production-widget-specimen-ui100.png) | [After](../artifacts/counter-readability-v1/after/09-production-widget-specimen-ui100.png) |

Additional after views include [UI scale 1.25](../artifacts/counter-readability-v1/after/10-production-widget-specimen-ui125.png),
[dark terrain](../artifacts/counter-readability-v1/after/11-production-widget-specimen-dark-terrain.png),
[urban terrain](../artifacts/counter-readability-v1/after/12-production-widget-specimen-urban.png),
and the [operational membership browser](../artifacts/counter-readability-v1/after/03-operational-membership.png).

The source snapshot under ignored `target/readability-before` preserves the
pre-correction code, including the earlier uncommitted work. Both versions use
the same capture harness, scenario, camera route, build profile and machine.
Executable and source hashes are recorded in
[measurement-setup.json](../artifacts/counter-readability-v1/measurement-setup.json).
One stale shared-target executable was detected by identical hashes and black
faces; that invalid after pass was rejected and replaced.

The final full-window images were visually inspected, including both UI scales
and all three specimen backgrounds. Faces read as blue/red, physical HQ levels
are readable text, selected brackets preserve faction identity, and the combat
symbol, count and separated readiness tracks remain distinct. The operational
header has clearance above its symbol. The before/after map views use the same
camera and paused state; the larger counters naturally affect the existing
label-overlap filtering.

## Verification and limits

The capture route checks exact paused `GameState` equality, an empty command
queue, stable UnitId selection, unchanged membership-cache generations and
zero camera-only source visits. Focused tests cover faction face coverage,
retained image handles, HQ size/hit geometry, actual HQ formation identity,
readiness tracks, group hover, overflow, visibility and selection behavior.

All required commands passed. The workspace suite passed 1,172 tests, with three
existing local-asset integration tests ignored by their default configuration.
The focused filters passed 18 micro-stack, 17 macro, 10 overview and 19 counter
tests (these overlap the workspace suite):

```powershell
cargo fmt --all -- --check
# Also checked all 29 literal include! Rust files directly; exact paths in the log.
rustfmt --edition 2024 --check <included-files>
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app micro_stack -- --nocapture
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app counter -- --nocapture
cargo build -p ech_app
```

The [check log](../artifacts/counter-readability-v1/checks/summary.log) records
the exact invocations, exit codes and test counts. Both native runs exited
successfully and passed the paused-state assertions above.

The [native record](../artifacts/counter-readability-v1/native-summary.json)
contains 13 captures per version, with lossless PNG conversion verified against
the renderer output. The [source and asset audit](../artifacts/counter-readability-v1/asset-verification.json)
confirms all 90 `ech_core`/`ech_sim` files and all 75 local V3 asset files remain
byte-identical to the start of this correction.

### Comparable performance observations

One paused pass per version used the same Windows machine, dev profile, scenario
and camera route. Each segment below contains 61 settled frames; screenshot and
transition frames are excluded. Values are milliseconds, median / p95:

| Segment | Before frame interval | After frame interval | Before main-world schedule | After main-world schedule |
| --- | --- | --- | --- | --- |
| Tactical | 28.69 / 31.03 | 29.31 / 32.25 | 24.52 / 27.02 | 25.06 / 27.61 |
| Operational | 30.30 / 32.79 | 30.35 / 34.02 | 26.30 / 27.99 | 26.20 / 28.85 |
| Pan return | 31.07 / 32.74 | 35.13 / 41.81 | 26.75 / 28.14 | 30.82 / 35.48 |

These are CPU-observed frame intervals and schedule wall times, not GPU or
presentation latency. The pan-return segment was slower after the change.
This single pass does not establish equal performance or a general improvement.
Both membership caches stayed at generation 1 and camera-only source visits
stayed at zero. The single initial tactical cache update measured 346 microseconds
before and 311 after; that is one startup sample, not a performance claim.
See [all measurements](../artifacts/counter-readability-v1/comparison.json) and
the raw `frame-times.csv` files in each capture directory.

### Remaining interaction checks

Native screenshots exercise production drawing and scripted camera/UI state.
They do not establish manual desktop pointer gestures. Manual checks remaining:

- Click normal and HQ counters and verify the correct unit/formation inspector.
- Open a grouped or overflow counter, select a member and page through its list.
- Drag the camera and release over a counter; no selection should occur.
- Hover grouped counters and HQs; verify group versus own-statistic labels and
  that popovers capture only their own bounds.

The existing bounded overlap policy can hide a presence behind a nearby HQ or
another counter. Its members remain in the labelled browser; counters are not
shifted to another geographical location. In the recorded macro view the blue
Division presence is discoverable through the selected-in-browser control.
No new collision solver, objective AI, map generation or sidebar redesign is
included in this correction.

The existing V3 river-overlay warning about 66 unresolved candidate shared
sides remains in the native log; mandatory Po topology is reported complete.
This visual correction does not change that data or warning.

## Changed files

The [complete changed-file list](../artifacts/counter-readability-v1/changed-files.txt)
separates this correction from earlier uncommitted work.

- `crates/ech_app/src/counter_style.rs`: palette, original artwork, command
  silhouette, shared dimensions, labels, tracks and retained-image tests.
- `crates/ech_app/src/units/micro_stacks.rs`: physical HQ labels, matching bounds
  and cached group/overflow hover summaries.
- `crates/ech_app/src/units.rs`: selected-only pins, hidden obsolete digits,
  actual HQ level labels and hover integration.
- `crates/ech_app/src/macro_overview_ui.rs`: concise local presence details.
- `crates/ech_app/src/counter_ui_probe.rs`: opt-in readability route wiring.
- `crates/ech_app/src/counter_readability_probe.rs`: production capture and
  explicitly labelled widget specimens.
- `docs/tactical-operational-counter-ui-v1.md`, `docs/architecture.md` and this
  guide: current presentation settings and verification record.
- `artifacts/counter-readability-v1/`: screenshots, checks, timings and hashes.
