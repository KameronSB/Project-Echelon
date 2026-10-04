# Zoom-based macro unit overview V1

The current representation adds a middle Formations level and restores physical-HQ double-click. See [Three-level force presentation](force-presentation-v1.md) for current controls, thresholds and verification; older verification below is historical.

Project Echelon keeps ordinary battalion/HQ simulation, movement, command
authority and the Northern Italy V2 assets unchanged. This is a client-local
presentation layer.

## Controls and meaning

- The existing view button cycles **Auto → Macro → Micro → Auto**. Auto enters
  overview at a projected microhex diameter of 22 UI pixels or less and returns
  to close view at 28 pixels or more. It reads the actual camera projection, so
  wheel input, explicit camera zoom and viewport changes use the same policy.
  Changing view policy does not move the camera.
- Each occupied visible macro has separate faction summaries. Badges show
  combat battalion count, physical HQ count and up to two formation presences.
  Ordinary unit counters and identity labels are suppressed in overview;
  selected units/HQs and existing clickable battle markers remain available.
- A presence such as **1st Infantry Division 6/9** means six physical battalions
  here out of nine current on-map battalions in that effective formation. It
  includes reserves and is neither strength nor readiness. HQs are counted
  separately and never enter that denominator.
- Hover or click a badge to inspect a paged local breakdown. Formation rows use
  the existing OOB formation selection, including its entire current command
  membership. Unit rows select an individual stable UnitId. Merely opening a
  macro never selects a local command subset or queues orders. Camera centring
  and close zoom are separate explicit buttons.
- **Terrain only** hides territorial faction tint. Ownership, territory
  boundaries, macro boundaries, terrain classifications and the terrain legend
  remain intact. In overview the tint has lower opacity to soften its inset
  microhex seams; terrain relief and geometry are unchanged.

## Data and bounds

Northern Italy membership comes from the loaded V2 `cells[coordinate].macro_id`,
including clipped/partial macros. No fixed 61-cell assumption or older metadata
is used. Geometry anchors/bounds use actual loaded members. The original
synthetic scenario continues to use its existing coordinate macro partition.

A shared cache rebuilds on occupancy, OOB structure, effective membership,
operational assignment time boundaries, map or visibility-policy changes.
Camera movement only projects cached summaries. Each battalion contributes to
one group: its current effective Division where applicable, otherwise its
appropriate independent Brigade/Regiment or fallback formation. Removed or
off-map units do not count as physical presence.

The existing visibility policy grants or denies whole factions. Denied factions
produce no rows or counts. Permitted factions have known roster denominators;
unassigned/unknown totals display `?`. A future contact-level fog-of-war policy
must explicitly withhold unknown roster totals at this same boundary.

The retained badge pool and paged breakdown bound the number of visible widgets.
Visible summaries displaced by overlaps or the badge limit remain accessible
through the visible-macros list. UI pointer surfaces consume pointer input so
summary interaction cannot fall through to map orders.

## Reproducible native check

```powershell
$env:ECH_OVERVIEW_CAPTURE = '1'
cargo run -p ech_app -- --scenario=italy
Remove-Item Env:ECH_OVERVIEW_CAPTURE
```

The opt-in probe captures the actual renderer at close and overview scales,
opens a local breakdown, switches terrain-only display and returns to close
view. It asserts automatic transitions, unchanged cached counts across camera
changes, exact authoritative state equality and an empty command queue.
Captures are written under `artifacts/zoom-macro-overview-v1/` as PPM images
(no new image codec dependency).

## Verification performed

- `cargo test -p ech_app macro -- --nocapture`: 12 passed.
- `cargo test -p ech_app overview -- --nocapture`: 8 passed (four overlap with
  the preceding filter). Covers hysteresis/override, marker restoration,
  selected unit/HQ retention, hidden factions, immutable simulation, and retained
  tint mesh handles as well as aggregate/UI behavior.
- `cargo fmt --all -- --check`: passed.
- `rustfmt --edition 2024 --check <included-file>`: passed for all 29 Rust files
  discovered through `include!` in the workspace.
- `cargo check --workspace --all-targets`: passed.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`: passed.
- `cargo test --workspace --all-targets`: 1,074 passed (417 app, 53 core,
  1 mapgen integration, 603 simulation; mapgen binary has zero unit tests).

The first aggregate run found an invalid reserve fixture (an ordinary Regiment
cannot receive that command). The corrected fixture attaches an independently
commandable Regiment to a Division, designates it reserve, and checks that all
12 members remain in the denominator. Subsequent focused/full runs pass.

`cargo run -p ech_app -- --scenario=italy` was attempted but Windows prevented
replacement of an already running `target/debug/ech_app.exe`. That earlier
session was preserved. The same source was built and run separately:

```powershell
cargo rustc -p ech_app --bin ech_app -- -o target/debug/ech_overview_capture.exe
$env:ECH_OVERVIEW_CAPTURE = '1'
.\target\debug\ech_overview_capture.exe --scenario=italy
Remove-Item Env:ECH_OVERVIEW_CAPTURE
```

The custom output build succeeds with two expected rustc output-path warnings;
the ordinary Clippy check remains warning-free. The native probe exits zero.
This is scripted production-renderer/interaction verification, not a claim of
manual desktop clicks. PPM captures were losslessly converted to PNG with PIL
for delivery. The inspected images are [close view](../artifacts/zoom-macro-overview-v1/01-close-auto.png),
[dense overview](../artifacts/zoom-macro-overview-v1/02-dense-overview-auto.png),
[breakdown](../artifacts/zoom-macro-overview-v1/03-local-breakdown.png),
[terrain only](../artifacts/zoom-macro-overview-v1/04-terrain-only.png), and
[restored close view](../artifacts/zoom-macro-overview-v1/05-close-restored.png).
See the [native log](../artifacts/zoom-macro-overview-v1/native-capture.log) and
[workspace test log](../artifacts/zoom-macro-overview-v1/workspace-tests.log).

Limits: the existing visibility boundary is faction-wide, not contact-level fog
of war. Overlapping badges use the visible-macros breakdown (the dense capture
shows three of six badges). Removing tint exposes the existing very dark
sea-level terrain at the lower map edge; its geometry/material classification
was preserved. No map regeneration, dependency upgrades, simulation edits,
combat/AI changes or commits were made.

## Files changed for this task

Existing working-tree changes were preserved. This task changed only:

- `crates/ech_app/src/main.rs` — plugin/module wiring.
- `crates/ech_app/src/overview.rs` — view policy, projection hysteresis, tests.
- `crates/ech_app/src/session.rs` — existing view controls and terrain-only button.
- `crates/ech_app/src/units.rs` — overview counter/label visibility and tests.
- `crates/ech_app/src/control_presentation.rs` — retained tint visibility/style and tests.
- `crates/ech_app/src/oob_panel.rs` — shared existing selection entry points.
- `crates/ech_app/src/macro_units.rs` — new aggregation/cache and tests.
- `crates/ech_app/src/macro_overview_ui.rs` — new bounded overview UI and tests.
- `crates/ech_app/src/macro_overview_probe.rs` — opt-in native verification.
- `docs/zoom-macro-unit-overview-v1.md` — this report.
- `artifacts/zoom-macro-overview-v1/` — five PNG captures and verification logs
  (`native.log`, `native-capture.log`, `workspace-check.log`,
  `workspace-clippy.log`, `workspace-tests.log`).
