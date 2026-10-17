# Bevy 0.20 migration

Validation date: 14-15 October 2026, native Windows MSVC.
Bevy 0.20.0 migration implemented and required Rust checks passed. Native rendering, save/state and paired optimized performance checks are recorded
below. Manual acceptance limits below
remain explicit; these are results from this task, not inherited claims.

## Protected baseline

- Repository: `E:\Project-Echelon`, native `x86_64-pc-windows-msvc`.
- Baseline: `80ebf1e680ec3ee82102001b7b30bd5eca7fc7df`, clean `main`.
- Remote: `https://github.com/KameronSB/Project-Echelon.git`.
- Migration branch: `chore/bevy-0.20-migration`.
- Worktree: `E:\Project-Echelon\target\bevy-020\worktree`.
- Build roots: `%TEMP%\ech-bevy-020\baseline-build` and
  `%TEMP%\ech-bevy-020\migrated-build`. On this machine `%TEMP%` is
  `C:\Users\KameronDesktop\AppData\Local\Temp`.
- Evidence: `E:\Project-Echelon\target\bevy-020`; all test saves and HUD
  preferences are isolated here. No original checkout branch switch, reset,
  stash, executable replacement, save write, merge or push is part of this task.

There were no uncommitted source changes to carry into the worktree. Initial
hash inventories cover 221 Rust files, six Cargo files, thirteen tracked assets,
ten V3 runtime package files and the existing original debug app executable.
Two existing player saves were copied into the evidence directory, with original
and copy hashes recorded. Tests never use the normal save or preference directory.

The V3 package is local and ignored by Git. The isolated worktree reuses
`E:\Project-Echelon\map-generation\output\northern-italy-v3` through a directory
junction. No map package or raw GIS data is regenerated. Capture output overrides
avoid writing into this shared package.

## Compatibility gate

| Dependency / boundary | Verified baseline | Selected target / constraint |
|---|---|---|
| Bevy umbrella | `=0.19.0` | `=0.20.0`, released 8 October 2026 |
| Bevy UI / UI renderer | `0.19.0` | `0.20.0` |
| Other enabled Bevy internals | Mostly `0.19.1` | One `0.20` family |
| Installed Rust / Cargo | `1.98.0`, Windows MSVC | Same toolchain for both builds |
| Workspace minimum Rust | `1.95` | `1.97.1`, Bevy 0.20's declared requirement |
| Third-party Bevy plugins | None | None added |
| `hexx` | `=0.25.0`, optional integrations disabled | Preserve pin and project coordinate wrapper |
| `serde` / `bincode` / `blake3` | `1.0.229` / `1.3.3` / `1.8.7` | Preserve simulation/persistence dependency pins |
| Bevy features | 18 explicit features, defaults disabled | Preserve explicit selection |
| Renderer | Standard materials / generated meshes | Preserve ordinary raster rendering |
| UI | Handwritten retained Bevy UI | Preserve layout and existing input routing |

Sources: [released announcement](https://bevy.org/news/bevy-0-20/),
[official migration guide](https://bevy.org/learn/migration-guides/0-19-to-0-20/),
[tagged Bevy manifest](https://github.com/bevyengine/bevy/blob/v0.20.0/Cargo.toml),
[versioned API documentation](https://docs.rs/bevy/0.20.0/bevy/),
and fetched crates.io release source. The sandbox's first `cargo info` attempt
could not see the new package; the approved registry query fetched `0.20.0` and
confirmed minimum Rust `1.97.1`. No unreleased main-branch API is used.

The actual baseline includes save/load, V3 rivers, supply and logistics despite
older first-slice exclusions in the root instructions. These existing systems
are preservation requirements; they are not new migration features.

## Applicable API audit

The migration must update transformed UI clipping, the legacy button boundary
and the camera's tone-mapping choice. Ordinary pointer and keyboard handlers,
command admission, fixed-tick ordering, camera controller and cache boundaries
remain part of the parity contract.

There are no project shaders, custom materials, BSN scenes, Bevy pointer-event
observers, text-input widgets or direct render-world extraction to convert.
Existing font loading already uses the byte-only API, and authored text sizes
are explicit. The selected features do not enable render-debug keybindings,
Feathers, Solari, DLSS, mesh shaders or a new picking backend.

See [UI readiness](bevy-ui-readiness.md) for the bounded follow-up screen proposal.
This migration does not redesign the HUD.

## Baseline verification

All commands below were run from the isolated worktree with an isolated
`CARGO_TARGET_DIR`, `ECH_SAVE_DIRECTORY` and `ECH_HUD_PREFS_DIRECTORY`.

| Command | Result |
|---|---|
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check @taskIncludedFiles` | Passed for all 34 literal `include!` targets |
| `cargo check --workspace --all-targets --locked --offline` | Passed |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | Passed |
| `cargo test --workspace --all-targets --locked --offline` | Retry passed: 1,480 passed, zero failed, 38 opt-in entries ignored |
| `cargo test --workspace --all-targets --locked --offline -- --ignored --nocapture` | Passed: 38 entries |
| `cargo test -p ech_app macro --locked --offline -- --nocapture` | Passed: 30 |
| `cargo test -p ech_app overview --locked --offline -- --nocapture` | Passed: 22 |
| `cargo run -p ech_mapgen --locked --offline` | Passed; read-only contract output |

The first baseline test build failed with OS error 112 / no disk space on `E:`,
before test execution. Only this task's disposable incomplete build directory
was removed; the retry uses the roomy temporary drive. This was an environment
failure, not a pre-existing failing test. Raw command logs remain in the evidence
directory.

Baseline integration workers additionally wrote and reloaded 26 immutable
pre-migration fixtures spanning save-envelope versions 1-4. Their manifest and
canonical continuation expectations are retained for migrated readers.

## Final implementation

The simulation crates, authoritative save codec, schemas, assets, rules and
command pathways have no content changes. All compatibility code is in
`ech_app`; fixed-tick scheduling and UI-to-command admission remain intact.

- Pin Bevy `=0.20.0`; raise declared workspace MSRV to `1.97.1`. Keep all
  eighteen explicit features and the existing non-Bevy pins. `wgpu` moves from
  `29.0.4` to `30.0.1` through Bevy; `winit` stays `0.30.13`. Bevy uses
  `glam 0.33.12`; `hexx` retains its own `0.32.1`, behind the existing coordinate
  boundary. There is one Bevy engine version, not an older parallel engine.
- The released legacy `Button` marker is private. A small app-owned `UiButton`
  retains `Node`, the native interaction component and `FocusPolicy::Block`.
  One scoped deprecated alias preserves the exact engine interaction TypeId and
  existing left-press/release/keyboard behavior. Consumers only change imports;
  no new observers, picking backend, widget callbacks or command routes are added.
- Required accessibility metadata exists before native first-frame bounds.
  Changed-only role/label synchronization runs after `AccessibilityUiSystems`
  and before accessibility publication, retaining last-text-child labels and
  unrelated attributes. The direct `accesskit =0.24.1` dependency is already in
  Bevy's closure; its role enum is required and not re-exported by Bevy.
- Shared clipping uses Bevy's released renderer polygon clipper over complete
  transformed ancestor stacks. Pointer capture stays exact in physical pixels;
  keyboard visibility requires positive joint area. HUD evidence checks all four
  corners with the existing half-physical-pixel allowance. Disjoint, rotated,
  scaled, thin and fully clipped cases have regressions.
- `Tonemapping` moves to `bevy::render::view`; `Linear` preserves the previous
  `None` grading/dither/clamp behavior. Camera controls and composition stay intact.
- Bevy 0.20 reports shaped UI text dimensions in physical pixels. The native
  readout-fit diagnostic stops multiplying DPI a second time. The actual layout,
  font sizes and fit limit are unchanged; a scale-1.5 regression covers it.
- Append five specific LF sidecar rules and one CRLF `rivers.json` rule to
  `.gitattributes`, keeping all seven original generic rules. Fresh Windows checkout had converted those V2 sidecars
  to CRLF, changing the byte-based save content fingerprint. Restoring the exact
  original/index bytes fixes this without altering content or the save schema.

The asset hash inventory initially described the isolated worktree's CRLF
checkout, not the original checkout's raw sidecar bytes. Final sidecar comparisons
also check the original checkout and baseline Git blobs; all five match exactly. The river file already matches the original runtime
bytes: its single terminal newline is CRLF, while Git stores LF. Its explicit
CRLF rule preserves that historical binding across checkout settings. This does
not retroactively equate fingerprints from earlier LF-river checkouts.
No asset content belongs in the migration diff. V3 runtime hashes remain unchanged.
Final protection audit confirms ten tracked runtime/data assets match the original
raw bytes. Three asset README files differ only by ordinary checkout EOL
normalization and have no content diff. An initial all-file byte assertion included
those Markdown files and was corrected to distinguish documentation from runtime
bytes; the final audited result is `logs/final-protected-state.json`.

There is no project WESL/WGSL conversion, flattened pointer-event observer,
BSN, editable-text widget, custom material or render-extraction migration to do:
these systems are absent. Font loading already uses the supported byte API.
No high-end renderer feature, physics dependency or new UI framework is enabled.

## Final checks and exact commands

Commands ran from the migration worktree using isolated target/save/preferences.
`--all-features` below is the required Clippy gate; ordinary checks, tests and
native app builds also use the actual explicit shipping feature selection.

| Command actually executed | Baseline | Final migration |
|---|---|---|
| `cargo fmt --all -- --check` | Pass | Pass |
| `rustfmt --edition 2024 --check` on all 34 literal include targets | Pass | Pass |
| `cargo check --workspace --all-targets --locked --offline` | Pass | Pass |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | Pass | Pass |
| `cargo test --workspace --all-targets --locked --offline` | 1,480 pass / 38 opt-in ignored | 1,497 pass / 38 opt-in ignored |
| `cargo test --workspace --all-targets --locked --offline -- --ignored --nocapture` | 38 pass | 38 pass |
| `cargo test -p ech_app macro --locked --offline -- --nocapture` | 30 pass | 30 pass |
| `cargo test -p ech_app overview --locked --offline -- --nocapture` | 22 pass | 22 pass |
| `cargo build --workspace --all-targets --locked --offline` | Covered by test/check builds | Pass before final diagnostic-only correction; final tests rebuild that correction |
| `cargo run -p ech_mapgen --locked --offline` | Pass, read-only contract output | Pass, read-only contract output |
| `cargo build --release -p ech_app -p ech_sim --example logistics_benchmark --example supply_benchmark --example v3_playable_benchmark --bin ech_app --locked --offline` | Pass | Pass |

All test failures are zero in the final required suite. Logs are under
`E:\Project-Echelon\target\bevy-020\logs`: `baseline-*`, `migrated-*`,
`final-{fmt,check,clippy,test,opt-in,macro,overview,mapgen}.log`,
`final-included-rustfmt.log`, and `final-test-summary.json`. The final suite
includes 17 added regressions. Optimized builds both retain the pre-existing
`SimulationResource::apply_command` dead-code warning; debug Clippy with denied
warnings passes. No claim is made that release Clippy was run.

The targeted dependency commands were `cargo info bevy@0.20.0 --registry crates-io`,
`cargo update -p bevy --precise 0.20.0 --offline`, then
`cargo update -p ech_app --offline` (zero further package updates; lockfile direct
edge). `cargo metadata` and dependency trees were retained for both versions.

Resolved failures are retained in the evidence rather than erased:

- Initial baseline test compilation ran out of `E:` space (OS 112); retry in
  isolated `C:` temporary output passed. Original build output was not deleted.
- AVG quarantined two generated `proc-macro2` build scripts as EvoGen, producing
  OS 5. The same happened outside the sandbox. Dependency build-script debug
  symbols avoided this without changing antivirus settings or app runtime
  optimization. Exact profile settings are below.
- The source audit identified tone mapping and clipping changes proactively.
  Compile failures exposed private button aliases and nested imports; those and
  one Clippy range-vector construction were corrected. The complete final gates pass.
- Initial migrated V3 native probe caught the diagnostic's double-DPI text size;
  its correction, regression and optimized native retry pass.
- The real V2 save initially rejected worktree CRLF content; the unchanged save
  passed against original LF bytes. Scoped checkout rules retain those bytes.
- Two inspector launcher attempts selected the wrong fixture and failed its
  encounter precondition. With the documented V3 defence fixture, both preserved
  baseline and migration fail the same HQ pointer-selection assertion (details
  below). No application code or test assertion was weakened to hide it.

## Save and authoritative-state evidence

The preserved baseline wrote 26 fixture cases spanning envelopes 1-4: legacy
(including V3 frontline), hierarchy, supply, V3 playable and logistics. Two fresh
migrated readers per case (52 processes) compared exact canonical checkpoint and
same-command continuation. All passed; no migrated writer regenerated expectations.
All 78 baseline artifact hashes are unchanged. The existing generic test's derived
cold-partition work counter is excluded by its comparable-work API; exact consumed
simulation work and canonical state remain compared. `ech_core` and `ech_sim`
source and their direct dependency versions are unchanged.

Two actual player saves were copied, never tested in their normal directory:

| Save | Loaded tick | Continued/reloaded comparison |
|---|---:|---|
| Native Continuation | 53 | 120 advance calls, 31 active ticks to terminal tick 84, then frozen state; 32 further reload calls exact |
| Save 1 | 96 | 120 active ticks plus 32 reload ticks exact |

Both builds validate the actual current content/map binding, restore exact
canonical checkpoint bytes, continue retained orders, write an isolated continued
save, decode/restore it, and compare continuation again. Canonical traces,
commands and continued-save bytes match exactly. Native production-menu Load
also passes for both copied saves: paused restoration and at least three normal
resumed ticks match uninterrupted continuation. Save 1's baseline native Load
was recorded earlier; Native Continuation's baseline retry uses preserved LF.

Original and copy SHA-256s remain:

- Native Continuation: `1ABE517C5AC469A001F8BEACE24E28710FB2CA161AF7E0235AF7AAF45AC4D74F`.
- Save 1: `9EC2696CB54B55C015DFF5FBDEBA9721617D6EF255A1E05A1F475BC45BF527CE`.

Evidence: `save-continuation/baseline-manifest.json`, its `comparisons` directory,
`logs/final-actual-save-comparison-summary.json`, `actual-save-evidence`, and the
ignored `player-save-harness` source. Player save traces add no new commands;
separate fixture workers exercise explicit commands and structural changes.
The standalone harness build and run recipes are retained in
`logs/actual-player-save-recipes.txt`; its actual migrated comparison command
shape was:

```powershell
cargo build --manifest-path 'E:\Project-Echelon\target\bevy-020\player-save-harness\Cargo.toml' --target-dir 'C:\Users\KameronDesktop\AppData\Local\Temp\ech-bevy-020\migrated-build' --locked --offline
& 'C:\Users\KameronDesktop\AppData\Local\Temp\ech-bevy-020\migrated-build\debug\ech_player_save_verifier.exe' '--save=E:\Project-Echelon\target\bevy-020\player-save-copies\Native Continuation.echsave' '--output=E:\Project-Echelon\target\bevy-020\actual-save-evidence\migrated\native-continuation-final' '--ticks=120' '--expect=E:\Project-Echelon\target\bevy-020\actual-save-evidence\baseline\native-continuation-original-asset-bytes'
```

The Save 1 run substitutes its copy, `migrated\save-1-final` and preserved
`baseline\save-1` expectations. Output directories must be fresh for a rerun.
A first PowerShell harness-build wrapper treated Cargo compilation stderr as
terminating output; the corrected wrapper completed with Cargo exit zero.
Bevy entity IDs are never compared as authority or stored in simulation identity.

A separate native baseline process also created a playable V3 save at tick 29.
A fresh migrated process loaded it through the production main menu, verified the
exact paused checkpoint, and resumed through tick 32 with canonical equality to
uninterrupted continuation. Evidence: `native/cross-v3-playable/{baseline,migrated}`.

## Native rendering and behavior

All entries here are real Windows executable/render/shader runs, not Linux or
headless claims. GPU: Radeon RX 6900 XT, Vulkan, AMD driver 26.2.2. Physical
capture is normally 2880x1620 for 1920x1080 logical size at desktop scale 1.5.

| Existing probe | Migration result / scope |
|---|---|
| Overview V2 / V3 | Pass: automatic close/macro/close, cache stability, local breakdown, terrain-only, selection/discoverability and unchanged authority/empty command queue |
| V3 geography | Pass: 2,230 cells, 16 actual parents, 247 canonical river sides, geographic labels, Lago di Garda, bounded contextual inspector |
| HUD unit / formation | Pass: twelve cases each, two window sizes and three UI scales, measured panels/buttons, clipped content and command dock |
| Commands / relocation | Pass: production framework handlers and explicit command admission; hierarchy/formation actions and movement/relocation routes |
| Rivers / supply | Pass: river crossing, movement/isolation/refill and normal save/restart routes |
| Supply view | Pass: menu/browser startup, toggle/persistence/overlay/save/load framework route |
| Defensive encounter | Pass: paused startup, under-pressure/frontline presentation, outcome and fresh restart |
| Player-save Load | Pass: copied real saves, production main menu, exact checkpoint and resumed ticks |
| Battle / counter routes | Paired optimized runs; detailed performance results below |
| Inspector pointer fixture | **Pre-existing failure in both versions:** expected HQ 1090 selected, actual selection None |

Inspector failure logs are `native/baseline/verified-inspector` and
`native/migrated/verified-inspector`. It stops at the same selection assertion
(line 312 baseline / 313 migrated); it does not establish a new engine regression
or successful native HQ-picking parity. Ordinary inspector rendering is separately
visible in the passing HUD probes. The unresolved pointer acceptance is on the
manual checklist. Existing unresolved candidate river coverage on 66 shared sides
is logged in both versions; mandatory Po topology is complete, assets unchanged.

Screenshots were actually reviewed, including migrated dense V3 overview, lake,
unit/formation HUD, battle pane, supply inspector, defensive encounter, and
baseline overview/lake/battle. Raw PPM and lossless PNG
copies remain under `native`; screenshot conversion changes only the evidence
format. No redesign, hidden-unit performance shortcut or reduced simulation work
was used. Framework-generated input is not an OS gesture claim.

## Performance

Measurements use the same native MSVC Rust 1.98.0 toolchain and optimized
runtime profile on Ryzen 9 5900X (12 cores / 24 threads), 32 GB RAM and RX 6900 XT,
Vulkan driver 26.2.2. There was no Cargo compilation or other task game running
during either paired performance batch. Scheduling/frequency were not pinned.
This is powerful desktop hardware, not a low-spec certification.

The first current pair runs baseline then migration; the repeat reverses that
order. An older baseline is retained for context, never substituted to improve
the comparison. Native frame observations are main-world wall intervals, not
GPU presentation latency. Simulation tick costs below are headless measurements
of `advance_one_tick`, with digest/output work outside the timer.

**Result:** no native frame p50/p95/p99 or active-simulation median/p95 metric stayed more than
10% slower in both independent paired runs (steady stages, excluding capture
transitions). Whole-child peak memory increases
remain measurable; longer and low-spec testing remains unverified. This is an
observation from these samples, not a guarantee for every scene or machine.

### Native battle frame distributions

The existing probe uses the synthetic Original view, AutoNoVsync, the same
cameras/selected battle, five-second warmup (at least 120 frames), one-second
settling (at least 30 frames) and five-second sample per case at speed 1.
Each sample advances five authoritative ticks and reports exact authority.

| Case | Baseline p50 / p95 / p99 ms | Migration p50 / p95 / p99 ms | First p95 change | Repeat p95 change |
|---|---:|---:|---:|---:|
| 01-1920-closed | 3.663 / 4.717 / 5.332 | 3.231 / 3.921 / 4.316 | -16.9% | -3.1% |
| 02-1920-open | 3.274 / 4.072 / 4.802 | 3.228 / 3.817 / 4.450 | -6.2% | -19.0% |
| 03-1366-closed | 3.484 / 4.734 / 5.548 | 3.808 / 5.254 / 6.205 | +11.0% | -31.9% |
| 04-1366-open | 3.409 / 4.335 / 5.194 | 3.277 / 4.414 / 5.461 | +1.8% | -13.6% |
| 05-1366-scale125-closed | 3.171 / 3.944 / 4.984 | 3.244 / 4.447 / 5.887 | +12.8% | -15.1% |
| 06-1366-scale125-open | 3.391 / 4.153 / 4.468 | 3.061 / 3.816 / 4.599 | -8.1% | -35.1% |

Both versions retain 1,728 UI nodes and identical authoritative tick results.
Total ECS entities are 5,126 baseline versus 5,190 migration (+64 / 1.25%);
these are presentation/runtime counts, not additional simulation units. The
first-pair slower closed 1366 tails reverse on repeat: p95 changes from +11.0%
to -31.9%, and scale-1.25 p95 from +12.8% to -15.1%. No gameplay work is removed.

### Paused, camera and accelerated dense-map routes

Existing CounterV2 and CounterV3 routes capture tactical/macro views, pan away
and restore, resize/UI 1.25/terrain-only, micro override and ordinary speed 5.
Paused authority, selected stable UnitId, empty commands and camera-only cache
stability all pass. These frame-bounded routes intentionally do not compare the
final accelerated tick as an identical-input determinism checkpoint.

First-pair medians remain around 6.2 ms, with steady-stage p95 about 6.7-7.2 ms.
The V2 speed-5 interval is 6.238/6.956 ms baseline p50/p95 versus 6.222/6.812 ms;
V3 is 6.231/6.995 versus 6.225/6.663 ms. Camera pan/restore, resize, tactical,
macro and micro stages have their complete p50/p95/p99 and schedule intervals in
`native/performance-comparison.{json,md}` and the reverse-order report.

Each paused stage has only 81 frames, so nearest-rank p99 is the single maximum.
The first V3 micro p99 increase (7.242 to 11.867 ms) does not repeat (17.146 to
11.757 ms on the reverse pair). Four different p99-only flags occur on repeat
and were negative in the first pair. These tails are retained as sample noise
requiring longer captures, rather than erased or described as repeatable engine
slowdown. Transition rows include capture/resize/warmup work and are separate.

### Whole-child memory

The launcher samples every 20 ms over the complete child lifetime, including
loading, assets and renderer; peaks shorter than that can be missed. OS peak
working-set values and every sample/read-failure count are retained separately.
The following are first-pair sampled peaks, not a feature-allocation delta:

| Probe | Baseline / migration working MiB | Baseline / migration private MiB |
|---|---:|---:|
| battle | 659.0 / 695.6 | 1002.6 / 1036.9 |
| counterv2 | 696.2 / 728.3 | 1296.5 / 1325.4 |
| counterv3 | 694.9 / 749.9 | 1291.8 / 1346.2 |

Across both pairs, sampled working-set increases are 4.6-9.9%; private-memory
increases are 2.2-6.4%. No reduction of units, terrain, simulation cadence or
features was used. Long-duration memory stability and representative low-spec
hardware remain manual follow-up checks.

### Separate simulation tick costs

The existing logistics/supply examples run ordinary V3, player source cutoff,
empty idle and a larger legal workload of 1,024 units / 7,057 cells. Each has
three repetitions. The playable example runs three existing encounter command
streams, 600 calls each, three repeats; active and terminal calls are separated.
Values below are microseconds, median across the three repetitions' respective
median/p95 statistics from the first current pair:

| Benchmark / workload / scope | Baseline median us | Migrated median us | Change | Baseline p95 us | Migrated p95 us | Change |
|---|---:|---:|---:|---:|---:|---:|
| logistics.json / larger-legal-policy-off / ordinary authoritative ticks | 1.900 | 1.900 | +0.0% | 432.100 | 475.900 | +10.1% |
| logistics.json / larger-legal-policy-on / ordinary authoritative ticks | 8.300 | 8.400 | +1.2% | 437.000 | 440.700 | +0.8% |
| logistics.json / ordinary-v3-player-cut-source-policy-off / ordinary authoritative ticks | 2.000 | 1.900 | -5.0% | 719.200 | 730.600 | +1.6% |
| logistics.json / ordinary-v3-player-cut-source-policy-on / ordinary authoritative ticks | 17.900 | 17.200 | -3.9% | 737.900 | 703.000 | -4.7% |
| logistics.json / ordinary-v3-policy-off / ordinary authoritative ticks | 2.600 | 1.800 | -30.8% | 29.900 | 23.600 | -21.1% |
| logistics.json / ordinary-v3-policy-on / ordinary authoritative ticks | 5.700 | 5.800 | +1.8% | 28.500 | 26.600 | -6.7% |
| supply.json / empty-idle-off / ordinary authoritative ticks | 0.300 | 0.300 | +0.0% | 0.300 | 0.300 | +0.0% |
| supply.json / empty-idle-supply / ordinary authoritative ticks | 0.400 | 0.400 | +0.0% | 0.500 | 0.500 | +0.0% |
| supply.json / larger-legal-off / ordinary authoritative ticks | 0.300 | 0.300 | +0.0% | 0.300 | 0.300 | +0.0% |
| supply.json / larger-legal-supply / ordinary authoritative ticks | 0.500 | 0.500 | +0.0% | 493.900 | 511.000 | +3.5% |
| supply.json / ordinary-v3-off / ordinary authoritative ticks | 0.300 | 0.300 | +0.0% | 725.700 | 741.200 | +2.1% |
| supply.json / ordinary-v3-supply / ordinary authoritative ticks | 0.500 | 0.500 | +0.0% | 738.300 | 760.600 | +3.0% |
| v3-playable/summary.json / capture-and-hold / active encounter ticks | 11.100 | 11.300 | +1.8% | 204.600 | 200.300 | -2.1% |
| v3-playable/summary.json / hold / active encounter ticks | 204.100 | 212.600 | +4.2% | 2961.700 | 2902.200 | -2.0% |
| v3-playable/summary.json / uncommanded / active encounter ticks | 5.800 | 6.100 | +5.2% | 834.300 | 795.300 | -4.7% |

All non-timing fields match exactly in both pairs across all six JSON files,
including 1,803 canonical V3 tick digests, commands/results, rules/fingerprints,
work counters, stock conservation, layout/resident/encoding sizes and sample
counts. Only explicitly listed observed durations are excluded from equality;
no broad field-name filtering or rewritten expected values is used.

The first larger-policy-off p95 flag (+10.14%) reverses to -11.84% on repeat.
No active-work timing metric stays above 10% in both pairs; terminal no-op
quantization is reported separately. Full results and explicit comparison
exclusions: `benchmarks/comparison.{json,md}`,
`benchmarks/comparison-repeat.{json,md}` and `repeat-consistency-analysis.json`.

The exact benchmark invocations (for each already built baseline/migration
`$taskBinRoot`) were:

```powershell
& "$taskBinRoot\logistics_benchmark.exe" "$taskBenchRoot\logistics.json"
& "$taskBinRoot\supply_benchmark.exe" "$taskBenchRoot\supply.json"
& "$taskBinRoot\v3_playable_benchmark.exe" '--assets=E:\Project-Echelon\target\bevy-020\worktree\map-generation\output\northern-italy-v3' "--output=$taskBenchRoot\v3-playable" '--ticks=600' '--repeats=3'
```

`$taskBinRoot` was `%TEMP%\ech-bevy-020\{baseline,migrated}-build\release\examples`;
current output roots were `benchmarks\baseline-current` / `benchmarks\migrated`,
and repeats `benchmarks\baseline-repeat` / `benchmarks\migrated-repeat`.
The ignored comparison scripts perform analysis only and retain raw input hashes.

## Reproduce with isolated PowerShell paths

These are native Windows commands, not WSL equivalents. Use a fresh PowerShell
process. The source branch stays in the isolated worktree; default play data is
never selected. Registry fetching must already be available for `--offline`.

```powershell
Set-Location -LiteralPath 'E:\Project-Echelon\target\bevy-020\worktree'
$env:CARGO_TARGET_DIR = 'C:\Users\KameronDesktop\AppData\Local\Temp\ech-bevy-020\migrated-build'
$env:ECH_SAVE_DIRECTORY = 'E:\Project-Echelon\target\bevy-020\migrated-tests\saves'
$env:ECH_HUD_PREFS_DIRECTORY = 'E:\Project-Echelon\target\bevy-020\migrated-tests\hud-prefs'
$env:CARGO_BUILD_JOBS = '4'
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG = '2'
$env:CARGO_PROFILE_DEV_BUILD_OVERRIDE_DEBUG_ASSERTIONS = 'true'
$env:CARGO_PROFILE_TEST_BUILD_OVERRIDE_DEBUG = '2'
$env:CARGO_PROFILE_TEST_BUILD_OVERRIDE_DEBUG_ASSERTIONS = 'true'
cargo fmt --all -- --check
cargo check --workspace --all-targets --locked --offline
cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings
cargo test --workspace --all-targets --locked --offline
cargo test --workspace --all-targets --locked --offline -- --ignored --nocapture
cargo test -p ech_app macro --locked --offline -- --nocapture
cargo test -p ech_app overview --locked --offline -- --nocapture
cargo run -p ech_mapgen --locked --offline
# Executes rustfmt --edition 2024 --check on the 34 discovered include! files:
& 'E:\Project-Echelon\target\bevy-020\logs\compatibility-inventory.ps1' -Phase review
$env:CARGO_PROFILE_RELEASE_DEBUG = '0'
$env:CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG = '2'
$env:CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG_ASSERTIONS = 'true'
cargo build --release -p ech_app -p ech_sim --example logistics_benchmark --example supply_benchmark --example v3_playable_benchmark --bin ech_app --locked --offline
```

The baseline release used the same Rust toolchain, `release` runtime optimization,
no incremental compilation and no app debug symbols. Only dependency build-script
symbol settings differ; they do not change the runtime workload. The final source
uses the complete ordinary shipping feature selection, not a broad renderer preset.

Actual native runs used this task-local wrapper, which records executable hash,
child-only environment, logs, exit status and whole-child sampled memory, then
waits for the existing probe to exit naturally:

```powershell
$taskExe = 'C:\Users\KameronDesktop\AppData\Local\Temp\ech-bevy-020\migrated-build\release\ech_app.exe'
& 'E:\Project-Echelon\target\bevy-020\logs\launch-native-verification.ps1' -Variant Migrated -Probe OverviewV3 -Executable $taskExe -EvidenceDirectory 'E:\Project-Echelon\target\bevy-020\native\migrated\overview-v3-final'
```

Other executed `-Probe` values: `OverviewV2`, `HUDUnit`, `HUDFormation`, `Commands`,
`Relocation`, `Inspector` (failed as disclosed), `River`, `Supply`, `SupplyView`,
`Defence`, `SaveLoadSave`, `SaveLoadLoad`, `Battle`, `CounterV2`, `CounterV3`. Launch-record JSON
contains each exact CLI, directory and probe environment. Output evidence paths
for new runs should be fresh to retain original screenshots. Cross-build workers:

```powershell
& 'E:\Project-Echelon\target\bevy-020\logs\compare-save-continuation.ps1' -Phase Compare
```

For ordinary manual play acceptance, this recipe is provided rather than claimed
as an executed free-play session. Keep other `ECH_*` probe flags absent:

```powershell
& 'C:\Users\KameronDesktop\AppData\Local\Temp\ech-bevy-020\migrated-build\release\ech_app.exe' --scenario=italy-v3-playable
```

The preceding isolated `ECH_SAVE_DIRECTORY` and `ECH_HUD_PREFS_DIRECTORY` remain
required. `italy`, `italy-v3`, `italy-encounter` and the documented supply/defence
CLI aliases select their existing scenarios. The shared ignored V3 package must
still be available; no fallback generation is provided.

## Remaining manual acceptance and rollback

The following are **UNVERIFIED**, not implied by unit tests or rendered probes:

- Physical OS camera pan/zoom/rotation/reset and geographic orientation; terrain,
  counter/HQ and Ctrl-selection under real pointer movement.
- UI-origin click/drag/scroll capture through release outside, map-click/zoom/order
  suppression, focus traversal, Space/Enter, Escape and nested popup closure.
- Manual scenario transitions, authored drawing/edit/fallback interaction, stack
  browsing and long free-play cadence across open inspectors/battle details.
- Screen-reader operation and manual HUD preference restoration across a fresh
  ordinary play session (framework persistence tests/native routes pass).
- Representative low-spec GPU/CPU hardware and long-duration memory stability.

Native computer-control APIs are unavailable in this tool environment. Real native
render execution and screenshots were possible; that does not supply physical OS
input or low-spec hardware coverage. The existing inspector pointer fixture failure
remains unresolved in the baseline and migration. Do not use this report to sign
off that checklist item without a manual run.

Non-destructive rollback: exit only the isolated test instance normally and return
to the untouched `E:\Project-Echelon` checkout on `main` at the baseline SHA. Its
original `target\debug\ech_app.exe` is preserved, including SHA-256
`7020878B110D8F5237D5A6C026D69126630E549DF4272E216CAC3F7C87CE0750`.
The migration uses a separate target directory, saves and HUD preferences; no
revert, stash, cleanup, branch switch or save conversion is needed. Retain the
migration branch/evidence for review; nothing is merged or pushed.

## Changed files and delivery

Three focused commits keep checkout-byte protection, the engine/UI bridge, and
documentation separate. The tested implementation commit is
`0cca148145d36f2c0bdb47dd1226b6afcdec199f`; preceding checkout-byte commit is
`c113cea`. Documentation is the final review commit.

Exactly 40 files change. Dependency and helper reasons are explained above;
the 23 narrow UI consumer changes only adopt the shared compatibility imports.
No asset or pure-simulation source file changes:

```text
.gitattributes
AGENT.md
AGENTS.md
Cargo.lock
Cargo.toml
README.md
crates/ech_app/Cargo.toml
crates/ech_app/src/camera.rs
crates/ech_app/src/clock.rs
crates/ech_app/src/combat/inspector.rs
crates/ech_app/src/command_cards.rs
crates/ech_app/src/counter_access.rs
crates/ech_app/src/counter_ui_probe.rs
crates/ech_app/src/defensive.rs
crates/ech_app/src/force_presentation_probe.rs
crates/ech_app/src/frontline.rs
crates/ech_app/src/frontline_objective.rs
crates/ech_app/src/geographic_probe.rs
crates/ech_app/src/hud.rs
crates/ech_app/src/hud_probe.rs
crates/ech_app/src/inspector_macro_probe.rs
crates/ech_app/src/macro_overview_probe.rs
crates/ech_app/src/main.rs
crates/ech_app/src/oob_panel.rs
crates/ech_app/src/operational_ui/local_inspector.rs
crates/ech_app/src/operational_ui/unit_inspector.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/river_probe.rs
crates/ech_app/src/save_load.rs
crates/ech_app/src/selection.rs
crates/ech_app/src/session.rs
crates/ech_app/src/supply_probe.rs
crates/ech_app/src/supply_view_probe.rs
crates/ech_app/src/toolbar.rs
crates/ech_app/src/ui_button.rs
crates/ech_app/src/ui_clipping.rs
crates/ech_app/src/ui_theme.rs
crates/ech_app/src/ui_theme_input_tests.rs
docs/bevy-0.20-migration.md
docs/bevy-ui-readiness.md
```

The final commit SHA and clean branch status are recorded in the delivery message;
`git rev-parse chore/bevy-0.20-migration` resolves that review tip. No original
checkout source or ordinary play artifact is a migration output.
