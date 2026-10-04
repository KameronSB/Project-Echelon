# Tactical and operational counter UI v1

Project Echelon's map counters are presentation objects. They do not create
formations, change command authority, add HQs or alter simulation cadence.

This document records the original counter milestone. The current operational
map uses [macro force totals and inspector-first interaction](inspector-macro-totals-v1.md).
Local formation fractions now live in the inspector, and the floating browsers
and fixed 32-entry operational pool described below are retired.

The current visual treatment includes the focused
[counter readability correction](counter-readability-v1.md). The original V1
verification and performance record below is retained as historical evidence.

## Counts and grouping

At tactical zoom, a combat row partitions actual on-map battalions by faction,
occupied microhex, existing combat profile and primary activity. Each battalion
appears once. Activity priority is routed, withdrawing, attacking, defending,
moving, blocked, then holding; it derives from existing unit/order/combat state.
Retreating participants consequently do not also enter a defending row. Travel
uses the simulation's occupied position, never both endpoints of a route.

Three combat rows per local stack are shown initially. Tactical overflow uses
`nB/mR`: n hidden battalions and m hidden rows; the local browser pages through actual stable
UnitIds. Readiness changes do not change the row ordering. Physical HQs have
their own symbol and their actual map position; they are excluded from combat
counts and never manufactured for display. HQ rows occupy separate slots above
their map anchor, while combat rows sit below it.

Operational counters represent **local formation presence**. A `2/9` counter
means two local battalions out of nine known, current on-map battalions in that
effective formation, including reserves. It is not strength, organisation or
readiness. Physical HQs never enter either number. A split formation may have
several local presences. These are views of one formation, not new formations.
Each battalion belongs to one effective Division or appropriate independent
Brigade/Regiment/fallback group; parent and child totals never both claim it.
Unknown identity/denominators use an explicit local aggregate, not an inferred
echelon. Visibility still uses the existing faction-wide knowledge boundary.
Each macro/faction has up to three formation rows plus overflow. The operational
pool displays at most 32 entries; the browser retains all omitted local rows
and explicitly reports hidden row and battalion counts.

## Anchors, selection and input

Membership identity, world anchor and projected UI rectangle are separate.
Micro stacks use the shared microhex coordinate conversion. Macro anchors are
fixed from actual loaded macro membership, including partial Northern Italy V2
parents. Camera visibility never changes membership or moves the world anchor.
Stable local slots and bounded overflow keep the association with the map;
off-screen counters are culled rather than clamped to an edge.

Singleton clicks select that UnitId. Group clicks open their actual local
membership. Individual member selection and whole-formation selection remain
explicit, separate actions. Formation actions use the existing OOB command
membership, which may include distant members. Opening a counter or browser
never issues an order. Selection persists through regrouping and zoom because
it is stored in stable gameplay IDs.

Counter and browser pointer surfaces consume their own input. Decorative
symbol strokes do not create independent blockers. Existing terrain orders,
camera controls, sidebars and command panels retain their behavior.

## Style and update boundaries

`crates/ech_app/src/counter_style.rs` owns dimensions, row gap, maximum collapsed
combat rows, colours, original line symbols and echelon marks. Tactical widgets
are 64 × 34 logical pixels; operational widgets are 88 × 38 and physical HQs
are 104 × 36. The HQ command tab and short staff fit inside that rectangle.
Original line artwork is rasterised
at four times resolution into cached templates, independent of emoji or military fonts.
The current simulation supports infantry and physical HQs; mixed
or unknown profiles have a neutral symbol. No simulation type was added.

The full face is Side A blue `#2F6EA5` or Side B red `#A83F43`, with cream
`#FFF8E7` text and symbols. Small A/B identifiers supplement colour. Hover and
selection have separate outlines, and selection has additional brackets.
Combat symbols have a dedicated count area and two separated readiness tracks.
The tactical echelon header is separate from the interior symbol; operational
presence headers use the actual formation abbreviation. An aggregate receives
no invented formation echelon.

Physical HQs use a command-tab silhouette and a readable REG HQ, BDE HQ, DIV HQ,
CORPS HQ, ARMY HQ or ARMY GP HQ label, derived from the formation that actually
references the physical unit as its HQ. Unknown kinds use HQ. They have no
combat-battalion count or aggregate readiness bars. Their hover reports their
own physical statistics explicitly. Names and exact statistics remain in the
inspectors and hover information.

Bars reuse `readiness::derive_readiness` for the exact represented UnitIds:
strength is summed current personnel divided by summed maximum personnel;
organisation averages each member's organisation ratio weighted by its maximum
personnel. HQs do not contribute. No equipment or unsupported readiness bar is
invented. Operational `*` activity means mixed activities; its detail lists the
constituent counts.

Content refreshes use simulation invalidations and existing cache revisions.
Camera motion projects retained content rather than rescanning membership or
traversing the hierarchy for every counter. Caches remain client-local,
disposable and outside authoritative state. Existing Auto hysteresis, explicit
Macro/Micro overrides and terrain-only tint controls remain available.
Hidden widget trees use `Display::None`. Each counter uses five UI entities:
root, face image, count text, activity text and a decorative leader. Original
stroke templates are cached; each retained face image is updated only when its
symbol, faction, echelon, bars or selection changes. Unchanged content never
uploads pixels. Panning can reuse a pool slot for different visible content.
The tactical pool is allocated once from the session's physical-unit count plus
16 slots, bounded to 32–256 widgets. It may grow in 16-slot increments when
content changes; camera motion never creates or destroys counters. Further
omissions remain in the browser.
The former 3D slabs are retained as selected-only geographical anchors; their
role/echelon artwork and obsolete stack digits stay hidden. Screen leaders
remain for selection or displacement beyond 16 logical pixels. Terrain-based
picking and internal world anchors remain unchanged.

## Build, run and native probe

```powershell
cargo build -p ech_app
cargo run -p ech_app -- --scenario=italy
```

The opt-in probe runs the production renderer with desktop input isolated:

```powershell
$env:ECH_COUNTER_CAPTURE = 'artifacts/tactical-operational-counter-ui-v1/after'
cargo run -p ech_app -- --scenario=italy
Remove-Item Env:ECH_COUNTER_CAPTURE
```

Set `$env:ECH_COUNTER_DETAIL_CAPTURE = '1'` before the same command to also
capture the densest actual local stack and a clearly labelled display-only
crowded grouping fixture. Remove that environment variable after the run.
The fixture uses production counter widgets for four defending infantry,
two defending unknown-profile battalions, one routed infantry and a separate
HQ. It adds no authoritative units or command actions.

The 1,080-frame route starts paused at the same actual battalion position
`(-4, -2)`: 1920 × 1080 logical window, tactical Auto, operational Auto, pan away
and back, resize to 1280 × 800, configured UI scale 1.25, terrain-only, explicit
Micro, repeated Auto threshold crossings, then speed five. The responsive UI
scale at the smaller window is 0.9375. At frame 900 it asserts exact
authoritative `GameState` equality, an empty command queue, stable macro cache
generation and retained UnitId selection. The accelerated segment checks that
ordinary ticks advance. Screenshots are renderer PPMs; PNG copies are lossless.

The frame CSV reports First-to-First wall intervals and First-to-Last main-world
schedule durations. Neither measures GPU completion or present latency.
Transition and screenshot frames are excluded from the named stage samples.
The baseline was compiled from an isolated clean source copy of commit
`ada8255915a0dbac28de253e391380e3b4a89570`, using the same probe, machine,
scenario, debug build profile and route as the implemented version.

## Manual interaction checklist

The scripted capture is not a claim of manual desktop clicks. Before release:

- Click an isolated battalion and a physical HQ; verify the matching inspector.
- Click a mixed crowded stack, page through all members and select an overflow
  member. Confirm the selected marker remains locatable.
- Inspect opposing forces around one battle and a retreating participant;
  confirm exclusive activity counts and unchanged battle-marker access.
- Browse a formation split across macros and an independent/ad hoc formation;
  compare local fractions with the effective OOB and verify whole-formation
  selection is explicitly labelled.
- Drag the camera from terrain and release over a counter. No unit should be
  selected. Click inside a popover and confirm no terrain order occurs.
- Cross Auto thresholds repeatedly, use both explicit overrides, pan away and
  back, resize the window, and exercise supported display/UI scales.
- Repeat at pause and speed five, toggle terrain-only and confirm ownership,
  geography, terrain legend and genuine gameplay warnings are retained.

## Verification results

The required suite passed: 1,145 tests (470 app, 70 core, two mapgen integration,
603 simulation). Focused filters passed: 16 micro-stack, 15 macro, nine overview
and 13 counter tests. Formatting includes direct checks of all 29 `include!`
Rust files. Commands and complete output are in the
[verification log](../artifacts/tactical-operational-counter-ui-v1/checks/summary.log):

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app micro_stack -- --nocapture
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app counter -- --nocapture
```

The log also records the complete `rustfmt --edition 2024 --check` invocation
with all 29 included-file arguments.

The standard `cargo build -p ech_app` also passed after the final capture.

Native rendering and capture are available on this Windows host. The retained
captures cover tactical and operational views, a real two-battalion stack,
the explicit seven-battalion view-model fixture, window/UI scaling and terrain
only. Pointer gestures remain covered by deterministic tests and the manual
checklist above; these screenshots do not establish manual desktop interaction.
The fixture uses a neutral unknown-profile symbol because the production
simulation has no armour profile. The existing visibility boundary remains
faction-wide; no new fog-of-war model was added.

The final renderer build used
`cargo rustc -p ech_app --bin ech_app -- -o target/debug/ech_counter_delivery.exe`
and ran `target/debug/ech_counter_delivery.exe --scenario=italy` with both probe
environment variables above. The custom output produces two expected rustc
output-path warnings; normal Clippy is warning-free. The launcher completed
successfully, all native assertions passed and the accelerated segment reached
tick 640. See the [native log](../artifacts/tactical-operational-counter-ui-v1/after/native.log).

Representative inspected images: [tactical](../artifacts/tactical-operational-counter-ui-v1/after/01-tactical.png),
[operational](../artifacts/tactical-operational-counter-ui-v1/after/02-operational.png),
[actual stack browser](../artifacts/tactical-operational-counter-ui-v1/after/06-actual-local-stack.png),
and [crowded fixture](../artifacts/tactical-operational-counter-ui-v1/after/07-crowded-view-model-fixture.png).
PNG conversion was checked pixel-for-pixel against the renderer PPMs. Panning
back restored the same counters; only seven of 4,665,600 image pixels differed.

### Performance observations

Both runs used the same Windows x64 machine, Rust 1.98, debug profile, 78-unit
Northern Italy V2 session, camera route and 150% display scaling. These are
bounded main-world observations, not a general performance claim:

| Stage | Before interval median / p95 ms | After interval median / p95 ms | Before / after schedule median ms |
|---|---:|---:|---:|
| Tactical paused | 31.775 / 36.289 | 30.480 / 32.310 | 27.287 / 26.008 |
| Operational paused | 33.161 / 35.408 | 32.570 / 35.624 | 29.371 / 28.241 |
| Pan restored | 33.176 / 35.377 | 31.545 / 33.139 | 29.332 / 27.331 |
| Speed five | 35.788 / 40.900 | 33.970 / 35.916 | 31.855 / 29.636 |

Both caches retained generation 1 throughout the paused camera route. Tactical
source visits were zero in that interval. Across 181 substantive cache updates,
the after-run median was 744 microseconds and p95 was 991 microseconds. The
baseline did not expose separate tactical cache durations. Full stages, sample
counts and schedule p95 values are in [performance.txt](../artifacts/tactical-operational-counter-ui-v1/performance.txt),
with raw CSVs in `baseline/` and `after/`. Reproduce the summary with:

```powershell
python tools/analyse_counter_capture.py artifacts/tactical-operational-counter-ui-v1/baseline/frame-times.csv artifacts/tactical-operational-counter-ui-v1/after/frame-times.csv
```

## Changed files

- `crates/ech_app/src/counter_style.rs`: central metrics and original artwork,
  retained face-image updates and selection/readiness visuals.
- `crates/ech_app/src/units/micro_stacks.rs`: tactical groups, activity partition,
  fixed slots, culling, selection/browser integration and cache diagnostics.
- `crates/ech_app/src/units.rs`: retained pool and reduced 3D anchors.
- `crates/ech_app/src/macro_units.rs`: summary-content invalidation and tests.
- `crates/ech_app/src/macro_overview_ui.rs`: compact local presences, bounded
  overlap handling and explicit local/whole-formation browsing.
- `crates/ech_app/src/selection.rs`: explicit effective-formation selection.
- `crates/ech_app/src/main.rs`: style and optional native-probe wiring.
- `crates/ech_app/src/counter_ui_probe.rs`: reproducible renderer/performance route
  and display-only fixture.
- `tools/analyse_counter_capture.py`: standard-library CSV summary tool.
- `docs/tactical-operational-counter-ui-v1.md`: this guide and verification report.
- `docs/architecture.md`: counter presentation architecture and guide link.
- `artifacts/tactical-operational-counter-ui-v1/`: before/after PNGs, raw timing
  CSVs, native logs and check logs. The complete artifact/file list is in
  [changed-files.txt](../artifacts/tactical-operational-counter-ui-v1/changed-files.txt).
