# Northern Italy V3 Playable Scenario Integration v1

From the repository root:

```powershell
cargo run -p ech_app -- --scenario=italy-v3-playable
```

This starts **Northern Italy V3 - Piacenza encounter**, paused, with player
Side A and the existing recurring Side B commander. The menu also offers this
encounter separately from Original, V2 encounters, V3 sandbox and V3 defence.
The HUD, commands, combat rules, observation boundary and opponent policy are
the accepted implementations. No UI redesign, supply, river rules or GIS work
is part of this integration.

## Existing asset setup and identity

The existing package must be present at
`map-generation/output/northern-italy-v3`. It is ignored external content, not
included in this source commit. Preserve the package already supplied to this
checkout; on another checkout provision that **same existing package**, with
the fingerprints below, at the same relative path. Startup never downloads,
generates, repairs or substitutes V2 for missing/invalid V3 assets. A checkout
without this package cannot launch this encounter.

The runtime reads ten files, totalling **3,408,075 bytes**:

- `northern_italy.echmap`
- `northern_italy_metadata.json`
- `northern_italy_macrohexes.geojson`
- `macro_membership.json`
- `terrain_catalogue.json`
- `terrain_rules_used.json`
- `candidate-data.json`
- `candidate-places.json`
- `candidate-rivers.json`
- `urban-observations.json`

The existing `build_complete.json`, `candidate-sources.json` and validation
receipts document provenance. This is the 1 October 2026 geographic registration
package, builder `0.2.0`, candidate schema 1 / scenario map version 3, using the
inherited spherical-Mercator odd-r lattice and modern 2020 data. It is an
experimental operational map, not a verified historical population model.
The binary is `ECHMAP02`, format version 2; that binary format number is distinct
from **map V3** and **playable scenario v1**. There are 2,230 active cells, 16
loaded macro parents and 25 city / 8 lake records. Runtime membership comes from
the loaded V3 package, including clipped parents.

| Identity | Value |
|---|---|
| Binary SHA256 | `3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c` |
| Existing build receipt canonical content hash | `66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33` |
| Saved scenario identity | `italy-v3-playable-v1` |
| Gameplay map BLAKE3 | `28306f2d83c47a9ab193acf2055df9c1c402de420f6ee7be18ada8279c4b7f95` |
| App asset/rule/scenario BLAKE3 | `69c5bfe4fcce0d44624a929cbe1155456fd55043c739a803ec5009b97c92047f` |
| Map-scoped place key | `echelon-spherical-mercator-odd-r-v1` / map V3 / `geonames:3171058` |
| Named target | **Piacenza**, global cell `9609489`, local hex **(1, -5)** |

The before/after recursive SHA256 manifests cover all 75 existing package files,
including older captures/registration evidence (293,190,438 bytes). All 15 build
receipt checksums matched before implementation. Final hash verification is
recorded with the verification results below. No package files are staged.
The validator's existing 66 optional unresolved river-side observations remain
diagnostics; no new crossing/combat effects or repairs were introduced.

## Five exact play/save/load steps

1. Launch with the command above. Click the top **Objective: Piacenza** status
   to inspect **Piacenza [geonames:3171058]**, global `9609489`, `(1, -5)` and its
   one-cell scope. The player Division and its existing frontline are selected.
2. In **Inspect**, use **Add objective**; click the gold-ring hex `(1, -5)`,
   leave **Hold**, minimum holders 1 and secure ticks 0, then **Confirm objective**.
   Choose speed 3 and **Resume**. Once Objectives reports **Secured**, **Pause**.
   Holding this operational point does
   not complete the scenario.
3. Open **Objectives**, choose **Edit objective**, choose **Capture and Hold**, click
   the adjacent hostile hex `(2, -5)` (global `9614440`), and **Confirm objective**.
   Resume briefly so the ordinary operation is moving. Open **Menu**
   → **Save Game**, enter `V3 Piacenza`, and choose **Save** (or explicitly
   **Overwrite save** if it already exists). Wait for the **Saved** notice.
4. **Close**, then **Menu** → **Return to Menu** → **Discard battle and return**
   → **Quit**. Relaunch `cargo run -p ech_app` to open the main menu.
5. **Load Game** → `V3 Piacenza` → **Load saved game**. After **Loaded**, **Close**;
   the exact saved tick is paused. **Resume** to continue. The ordinary capture
   operation can secure/retain `(2, -5)` while scenario defence remains at
   Piacenza. **Menu** → **Restart encounter** restores the original paused
   tick-zero encounter, not the saved checkpoint.

Saves normally live under `%LOCALAPPDATA%\Project Echelon\saves`. Opt-in test
evidence isolates saves and HUD preferences under ignored `target`; it never
uses the player's save directory. The existing [HUD](player-hud-v1.md) and
[Save/Load](save-load-v1.md) documentation remains applicable.

## Scenario and operational authority

`ech_sim::build_v3_playable_encounter` constructs a fresh pure-Rust scenario
only from an already validated `ImportedMap`. Fixed authored spawn source IDs
are checked against their actual loaded coordinates. Side A and Side B each
have a standard three-Regiment / nine-Battalion Division and exactly one
physical Division HQ: 20 units total. There is no display-created HQ or second
opponent commander. Territorial initial conditions are scenario data; later
control changes use ordinary movement/combat capture.

The Piacenza binding checks the exact GeoNames record, name, source reference,
anchor/member global ID, grid/map version and unique loaded traversable target.
Missing or ambiguous bindings fail closed. Geographic label offsets never
define targets. **The named objective means this one hex, not all Piacenza
urban member cells.** The adjacent operational capture hex is an ordinary hex,
not a second named city or supply hub.

Construction validates spawn capacities, real HQ identities and complete
friendly relocation layouts for both sides, the player frontage, approach
routes and existing Hold/Capture eligibility. All six potentially committed
opponents are checked against all three approach cells: 18 bounded queries,
plus both ten-participant HQ previews. These are startup checks, not frame work.
The one Division-authored edge
is `(1, -5)` → `(2, -5)`. The friendly player HQ deployment destination is
`(-3, -5)`, facing East. An earlier proposed destination failed the unchanged
bounded relocation solver and was corrected in authored scenario configuration,
not patched during play.

The commander uses its existing three approach offsets relative to the authored
objective: `(2, -6)`, `(2, -5)`, `(1, -4)` for V3. For the original V2 objective
the derived values are byte-for-byte the original `(1, -4)`, `(1, -3)`, `(0, -2)`.
Its cadence, reconsideration/retry limits, reserve commitment, local estimator,
command admission and combat formulas are unchanged.

Scenario victory is separate from operational objectives: Side B wins after
16 consecutive uncontested holder ticks at Piacenza; Side A wins at tick 384
if that enemy hold did not complete. Termination freezes the authoritative
encounter. Operational Hold/Capture and Hold use the existing selected
formation/frontline, participant snapshot, ownership, scope and validators.
No distant city becomes eligible merely because it has a label.

## Persistence and caches

The `ECHSAVE1` / version-one codec and all existing serialized records retain
their layout. No field was appended to `EncounterState` or `SaveMetadata`.
Existing scenario slugs and v1 content fingerprints remain unchanged. New saves
explicitly identify `italy-v3-playable-v1`; the CLI also accepts the short
`italy-v3-playable` launch alias. An unversioned playable save tag is rejected.

The new encounter combines the existing immutable asset/rule digest with its
versioned scenario and named-target configuration identity. Restore validates
both map and content fingerprints, player Side A, exact Piacenza binding and
retained stable player/opponent formation IDs before installing isolated state.
V2 cannot be reinterpreted as V3. Restore does not rebuild the encounter, issue
opening orders, plan routes, project frontlines or advance time.

The existing snapshot retains movement/combat/operation progress, hierarchy,
temporary assignments/expiry, relocation holds, manual supersession, AI memory
and ID allocators. These are host-authoritative records, not unrestricted
client views; no networking was added. The frontend resolves and caches the
immutable named binding at fresh/load installation. Existing target metadata,
OOB/formation and macro caches remain in use; HUD/camera changes do not route
units or rescan the map/roster for this feature.

## Verification and measured limits

Raw logs, state traces, saves and screenshots stay
under ignored `target/v3-playable-integration-v1`, outside the source commit.

The headless and native probes submit ordinary stable-ID commands or use
rendered production UI handlers with framework-injected pointer/Interaction
input. They do **not** claim manual OS input. They never force positions,
control or terminal outcomes. The attachment persistence test explicitly injects
one initial OOB fixture with a hosted ad hoc group and temporary operational
assignment; subsequent continuation uses ordinary validated commands. This
does not implement runtime arbitrary group creation.

Release benchmarking was attempted but Windows denied execution of a pinned
dependency build-script executable (`zmij`, OS error 5), including in an
isolated target directory. Measurements therefore use the unoptimized debug
profile and do not claim release performance. Timing is observational, with
declared sample scopes rather than machine-specific test limits.

### Executed verification

The final source was verified on 12 October 2026 with Rust/Cargo 1.98.0,
Windows x64. Applicable instructions are the repository's root `AGENTS.md`;
the initial worktree was clean on `main` at
`1b73e5885c2adb2994379633ef26d1f50d6fe16c`. Accepted HUD and Save/Load were
audited as completed features. No dependency or pinned version changed.

| Exact command | Result |
|---|---|
| `cargo fmt --all -- --check` | PASS |
| `rustfmt --edition 2024 --check $taskIncluded` | PASS: 33 include targets, exact enumeration command below |
| `cargo check --workspace --all-targets` | PASS |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | PASS |
| `cargo test --workspace --all-targets` | PASS: 1,410 passed, 16 intentionally ignored, no failures |
| `cargo build --workspace --all-targets` | PASS, debug all-target build |
| `cargo test -p ech_app v3_playable -- --include-ignored --nocapture` | PASS: 6 tests, including external package/HUD/restore tests |
| `cargo test -p ech_sim --test v3_playable -- --ignored --nocapture` | PASS: 5 real-package tests |
| `cargo test -p ech_sim --test v3_playable_process v3_playable_disk_exit_relaunch_same_input_continuation -- --ignored --nocapture` | PASS: 8 cases, exited writer and two fresh readers per case |
| `cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture` | PASS: existing ordinary crossing/combat regression |
| `cargo test -p ech_sim --test save_load_process external_v3_disk_process_frontline_continuation -- --ignored --nocapture` | PASS: existing V3 frontline checkpoints at ticks 100 and 300 |
| `cargo run -p ech_mapgen -- validate map-generation/output/northern-italy-v3` | PASS: existing package validator, no generation |
| `cargo run -p ech_app -- --scenario=italy-v3-playable` | PASS: native launch, exercised normal Save Game with opt-in framework input |
| `cargo run -p ech_app` | PASS: fresh-process main menu and normal Load Game with opt-in framework input |
| `target/debug/ech_app.exe --scenario=italy-v3-playable` | PASS: opt-in native Hold/Capture, defeat/victory and exact restart routes |
| `target/debug/ech_app.exe --scenario=italy-objectives` | PASS: preserved native V2 Hold/Capture/combat, manual supersession, all three force views and exact restart |
| `target/debug/examples/v3_playable_benchmark.exe --ticks=600 --repeats=3 --output=target/v3-playable-integration-v1/benchmark-final` | PASS: final-source comparable headless measurements |
| `git diff --check` | PASS |

The complete suite includes accepted HUD/input/selection/hierarchy, three-level
effective membership, relocation/cancellation/holds, objective ownership,
save validation/continuation, macro/overview and existing V2/V3 regressions.
Existing expected outcomes were retained. The pre-integration V3 frontline
baseline and final source have identical canonical authority, commands, ticks
and comparable work for every one of 140 continuation samples at each of the
100/300 checkpoints. The disposable partition counter alone is normalized in
that pre-existing comparison; raw counters remain recorded.

Direct `rustfmt` checked the two app frontline included tests, the two offensive
included tests, the three toolbar included tests, and all 26 state included test
files found by `rg -l 'include!' crates -g '*.rs'`. This enumerates the actual
`include!("...")` arguments relative to each containing file; no include target
was omitted because Cargo's module discovery does not find it.

```powershell
$taskFiles = rg -l 'include!' crates -g '*.rs'
$taskIncluded = foreach ($taskFile in $taskFiles) {
    $taskText = Get-Content -LiteralPath $taskFile -Raw
    foreach ($taskMatch in [regex]::Matches($taskText, 'include!\("([^"]+)"\)')) {
        Join-Path (Split-Path $taskFile) $taskMatch.Groups[1].Value
    }
}
rustfmt --edition 2024 --check $taskIncluded
```

### Behavior and disk/process evidence

- Uncommanded Side B travels normally, starts real combat at tick 29, captures
  Piacenza and wins at **81** after its continuous 16-tick hold. Native evidence
  records active combat and holding before defeat.
- A faction-authorized `IssueGroupAreaAdvance` for player Battalions
  `1002..1009` to Piacenza changes the commander's later behavior and produces
  player victory at **384**. It does not force a battle if the observed defence
  deters one. Legal withdrawal to `(-3, -8)` produces defeat at **43**.
- Existing controls admit Hold at Piacenza, then Edit/Capture and Hold at the
  nearby hostile `(2, -5)` / `9614440`. Native picking/confirm/clock handlers
  change real ownership, retain physical holders for at least 20 ticks, cancel
  the operation and restart exactly. This initially empty hostile capture point
  does not invent combat; combat is independently demonstrated by the encounter
  and preserved V2 flow. Operational completion never substitutes for scenario
  victory. Both native terminal runs and the control flow restart to exact
  initial authority, paused tick zero and an empty command queue.
- The final native save process pauses **actual active combat at tick 30**, uses
  Save Game and explicit overwrite confirmation in its isolated test directory,
  exits, and relaunches. The new process uses main-menu Load Game, validates the
  exact canonical checkpoint and paused tick, then resumes through **33** with
  exact uninterrupted same-input equality. No opening commands are replayed.
- Eight separate disk/process cases save during movement, combat, Hold,
  Capture and Hold, moving relocation, completed relocation holds, temporary
  attachment and terminal state. Each compares the exact frozen boundary plus
  **140 subsequent same-input ticks** and command results across two fresh
  reader processes. Admitted manual intervention is part of those traces.
  The injected initial attachment expires after its inclusive tick-12 endpoint;
  tick 13 restores administrative Regiment 111 membership, with all nine
  physical Battalions counted exactly once and no new HQ.

The final native 47,055-byte combat save observed snapshot 4.222 ms, encode
1.520 ms, flushed disk publication 6.137 ms, and isolated read/decode/asset
validation/restore 188.457 ms. These are **one observed roundtrip**, not a p95
or a general latency guarantee. Save identity equals the fingerprints above.

### Comparable headless measurements

Windows NT 10.0.19045.0, AMD Ryzen 9 5900X processor model, 24 available logical
processors, unoptimized debug profile, the same 2,230-cell / 20-unit encounter.
No affinity/frequency pinning is claimed; total RAM/physical core count could
not be independently queried because CIM access is denied. The benchmark
performs one unmeasured warm load, three hot loads, then three repetitions of
each 600-tick case. No competing Cargo/native app process runs during sampling.

Hot-load median/p95/max: **171.519 / 175.646 / 175.646 ms** (three samples).
Validated construction median **147.707 ms**, range **146.849..151.266 ms**
(nine samples, including all 18 startup approach checks and both HQ layouts).
Tick timing wraps only `advance_one_tick`; canonical checking, index validation,
snapshot/codec/restore, trace output and explicit continuation checks are outside
the tick timer. Terminal no-op ticks are excluded from the following statistics.
Median and p95 columns are medians of the three repetition statistics; maximum
is the largest observed value across repetitions.

| Case | Active ticks per repetition | Tick median / p95 / max ms | Movement searches / visited nodes | Max one-tick searches / nodes |
|---|---:|---|---:|---:|
| Uncommanded | 81 | 0.0455 / 8.5588 / 85.3197 | 8 / 12,934 | 3 / 6,423 |
| Hold Piacenza, secure interval 12 | 71 | 1.8099 / 30.5010 / 87.3628 | 20 / 26,879 | 3 / 6,423 |
| Capture and Hold `(2, -5)` | 384 | 0.0890 / 1.6668 / 91.6830 | 56 / 13,072 | 15 / 6,466 |

Work includes ordinary player admission and ticks, excludes construction and
diagnostic continuation. Search/node maxima are separate observations and need
not occur on the same tick. Existing producer/horizon/map bounds remain in force;
no new timing limit was imposed. Commander decisions/commands total 13/6,
17/12 and 51/12 respectively. The Hold-only case loses at 71; the Capture case
takes an empty hostile cell, retains holders and wins the separate scenario at
384. All repetitions have identical per-tick canonical authority and work.

Every tick-20 codec checkpoint restores exactly and continues for 32 same-input
ticks identically; fresh construction equals exact initial authority. Encoded
authority/save sizes are respectively 45,997/46,247, 53,517/53,767 and
61,008/61,258 bytes. Median snapshot/encode/decode/restore costs (ms) are
2.284/1.131/3.390/1.992, 2.403/1.353/3.909/1.993 and
2.464/1.517/4.452/2.015. No disk I/O is included in these codec measurements.
The benchmark uses its own declared content-hash domain and writes no
app-loadable save file; actual app save identity is tested independently.

An external 10 ms sampler took 1,893 samples: peak sampled private memory
**40,390,656 bytes**, sampled working set **55,713,792 bytes**, retained process
peak working set **55,750,656 bytes**. This is the entire headless diagnostic
worker, including loading, traces, snapshot copies and codecs. Sampling can miss
short peaks; it excludes renderer/GPU memory. Spikes near 90 ms demonstrate that
the unchanged debug solvers are **not proven to fit a 16.7 ms frame budget**.

### Final native frame measurements

The final source-built executable was run sequentially with the existing
objective and playable-encounter probes, each actual exit code 0/PASS. The
binary SHA256 was
`45f55363f6bff2b27a587a7ec748cfad964d07269d7e4662a46a94cf676e9ab4`.
Same Windows/debug host as above, 2,230 cells / 20 units, selected Division 110,
Auto macro overview, logical 1280×720 / physical 1920×1080, DPI 1.5, UI scale 1,
Fifo present mode, identical orthographic camera (FixedVertical height 44,
scale 1). Speed 3 requests 12 ticks/s. No competing Cargo/native app process
was run. Input/control/dialog conditions differ by the explicitly named case.

| Case / phase | Frames | CPU First-to-Last median / p95 / max ms | Inter-frame median / p95 / max ms | Tick median / p95 / max ms |
|---|---:|---|---|---|
| Hold → Capture, running | 130 | 25.075 / 42.003 / 116.670 | 28.506 / 37.932 / 112.654 | 1.872 / 15.207 / 87.392 (50 ticks) |
| Hold → Capture, paused | 217 | 24.689 / 27.030 / 84.802 | See raw phase summary | No ticks |
| Uncommanded defeat, running | 170 | 23.286 / 27.645 / 82.853 | 26.735 / 31.520 / 86.468 | 0.136 / 28.738 / 36.674 (59 ticks) |
| Fortified victory, running | 1,132 | 23.143 / 25.045 / 34.985 | 26.585 / 28.621 / 39.984 | 0.099 / 0.127 / 0.551 (365 ticks) |

Automatic sampling begins five seconds after Playing. First two captured
boundary frames, pause/speed changes and adjacent frames, and terminal/Menu/
restart frames are excluded from these phase distributions. The driver does not
publish clock observations after terminal/Menu, so its default speed/tick-zero
CSV fields are not interpreted as resumed authority or restart. All-inclusive
statistics remain recorded; their maxima including restart were about
149/154/153 ms. Defeat/victory paused startup occurred before auto capture and
has no filtered paused samples. The final terminal gameplay tick is included.

First-to-Last is CPU main-world schedule wall duration. Inter-frame includes
scheduling/presentation waits; neither is GPU completion or isolated HUD cost.
Screenshot/probe overhead is included. No filtered running frame discarded
accumulated time or retained a whole-tick backlog. This is one native capture
per flow, not a repeated FPS or release benchmark. Raw final CSVs, conditions,
filters and summaries remain under `native/final-timing` and
`native/frame-summary-final.{json,md}`. Macro badges can partly overlap the
objective's map label; the existing top status and exact inspector retain
discoverability. No further counter/layout redesign was undertaken.

### Changed files

Only these 16 source/documentation files belong to this milestone:

| File | Change |
|---|---|
| `crates/ech_sim/src/v3_playable.rs` | New immutable named binding, authored encounter and startup validation |
| `crates/ech_sim/src/lib.rs` | V3 scenario exports |
| `crates/ech_sim/src/playable_encounter.rs` | Existing state constructor and objective-relative approach configuration; no serialized fields |
| `crates/ech_sim/src/playable_encounter/tests.rs` | Exact V2 approach/boundary regression |
| `crates/ech_sim/tests/v3_playable.rs` | Real-package natural outcomes, binding rejection, Hold/Capture and restart |
| `crates/ech_sim/tests/v3_playable_process.rs` | Eight disk/process continuation cases |
| `crates/ech_sim/examples/v3_playable_benchmark.rs` | Comparable bounded work/timing/memory evidence |
| `crates/ech_app/src/session.rs` | Separate menu/CLI/save identity, cached binding, verified asset path and existing restart lifecycle |
| `crates/ech_app/src/playable_encounter.rs` | Named exact-target label on existing marker |
| `crates/ech_app/src/hud.rs` | Name/status and exact target in accepted HUD/terrain inspector |
| `crates/ech_app/src/frontline_objective.rs` | Exact named target in existing cached objective inspector |
| `crates/ech_app/src/frontline_objective_probe.rs` | Existing controls/picking proof for V3; V2 expectations retained |
| `crates/ech_app/src/playable_encounter_probe.rs` | Rendered restart through accepted Menu, visibility proof and timing boundary |
| `crates/ech_app/src/save_load.rs` | New scenario fingerprint/context validation, focused tests and real mid-combat native checkpoint |
| `crates/ech_app/src/timing_capture.rs` | Flush opt-in frame evidence after probe exit; ordinary gameplay unchanged |
| `docs/v3-playable-integration-v1.md` | Audit, setup, play/save/load steps, contracts, evidence and limits |

No GIS assets, saves, captures, logs, build artifacts, secrets or unrelated work
are staged. Existing V2/V3 package hashes and expected regression outcomes are
preserved. The final recursive hash comparison reports **75/75 files unchanged**,
293,190,438 bytes, zero differences.
