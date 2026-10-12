# Project Echelon Player HUD Consolidation v1

This milestone consolidates presentation without changing counters, simulation
rules, scenario assets, command authority, save format or the accepted Save/Load
v1 boundary. The HUD uses retained Bevy widgets and existing command handlers.
No dependencies or pinned versions changed.

## Normal play

Launch with `cargo run -p ech_app`, then choose **Main Menu → Scenarios → Playable
→ Northern Italy V2 - Objective encounter → Start selected scenario**. This uses
the checked-in Northern Italy V2 map.
The initial session is paused. The top strip contains the date, pause/speed
controls, force view, terrain tint, objective status and **Menu**. Objective
status opens details. Space and the existing number-key speed shortcuts remain.

**Command** collapses/reopens the left dock. At larger windows the OOB sits above
details; smaller windows switch between **OOB** and the detail tabs. **Inspect**
shows the existing physical-unit, formation or local context, including its
orders and member browsing. **Battle**, **Relocate**, **Orders**, **Objectives**
and **Terrain** select the corresponding retained view. Changing layout never
selects units, changes membership, centres the camera or submits an order.

**Menu** contains **Save Game**, **Load Game**, **Restore layout**, the existing
return-to-menu confirmation and encounter restart where applicable. Named-save
dialogs and overwrite confirmation retain their accepted behavior; the main
menu still offers Load Game after a process restart. Saves remain in
`%LOCALAPPDATA%\Project Echelon\saves\<name>.echsave`. On the tested machine,
this is `C:\Users\KameronDesktop\AppData\Local\Project Echelon\saves\<name>.echsave`.

Drafts retain their canonical confirm/cancel controls. Collapsing or switching
away from an unconfirmed frontline, offensive, objective, fallback or relocation
draft shows feedback and leaves the draft intact. Escape and text-focus priority
are preserved. An objective being inspected after admission is not a draft.

**Developer** (also F3) is off by default. Its **Work / AI**, **Terrain / GIS**
and **Ownership** tabs retain raw observations. Player-facing queued/accepted/
rejected feedback has a separate bounded notification line; persistent warnings
have their own line, so old status text cannot crowd out a new action. Existing
objective, defence and relocation panes retain their full messages. Normal views
retain failed-contact, unresolved, coverage, readiness and relocation warnings.
Developer reads do not invoke
authoritative planners, projection, pathfinding or HQ solvers.
F3/F10 closing restores the previous inspection pane. **Next operational detail**
opens Ownership; **Next offensive detail** there continues the same client-local
paging handler.

Five play checks:

1. Select a Battalion, then double-click a friendly physical HQ. Inspect physical
   versus formation selection, Ctrl multi-selection, orders, members and Back.
2. Collapse/reopen Command; switch OOB/Inspect at a small window. Scroll lists and
   use filters/search. Type in search and verify map hotkeys do not fire.
3. Use the existing Corps/Army controls and Hold/Capture, frontline or relocation
   controls. Draft, cancel, draft again and explicitly confirm; inspect feedback.
4. Open a battle marker, page both sides, select participants, pin/centre/close;
   cycle Tactical/Formations/Macro and terrain tint. Open Terrain and Developer,
   then close them and verify the released map area accepts input.
5. Menu → Save Game → enter a name → Save (Overwrite save for an existing name).
   After the saved notice, Close; exit the app and relaunch. Choose Load Game in
   the main menu, choose the named save and Load saved game. Close the loaded
   notice, verify the saved tick is paused, then Resume. Menu → Restore layout
   restores the dock without commands.

## Control and blocker inventory

| Previous location | New location | Preserved behavior |
|---|---|---|
| Large top-right clock | Compact top strip | Pause/Resume, speed down/up, levels 1–5, Space and number keys |
| Floating scenario/session slab | Menu; view/tint/status in top strip | Save/Load, return/discard/continue, scenario menu, Quit and encounter restart |
| Top-left OOB browser | Left dock OOB pane | Search, filters, scope, disclosure, scroll/page, focus, follow/locate/reveal, size and hide controls |
| Always-present bottom-left inspector | Contextual Inspect pane | Physical unit, formation, local occupants, orders, members, readiness, overlap, Back and existing selection gestures |
| Oversized bottom toolbar | Scrollable compact dock actions | Existing enabled/disabled rules, hierarchy, move/attack/halt/queue, frontline, offensive policy/role and objective actions |
| Floating runtime command cards | Bounded paged OOB command-formation strip | Runtime Corps/Army selection through the same handler; two cards per page |
| Draggable wide battle window | Battle pane | Pin, Centre, Close, attacker/defender browsing, stable participant selection, paging and knowledge filtering |
| Separate relocation panel | Relocate pane | Begin, destination/facing, preview, explicit confirm/cancel, hold/retry/cancel-plan controls |
| Separate objective panel/inspector | Objectives pane | Hold and Capture and Hold, target, parameters, handoff, confirm/cancel, lifecycle and result text |
| Ordinary right defence diagnostic wall | Orders pane; raw observations in Developer | Defensive policy, coverage warnings, fallback, segment/responsibility and explicit drawing controls |
| Right terrain/GIS readout | Developer → Terrain / GIS | Original raw terrain and source observations, scrollable |
| Right terrain legend | Terrain pane | Existing terrain colors, classifications, rivers and attribution |
| F3 work/HQ diagnostics, F10 ownership, offensive detail pages | Labelled Developer tabs | Retained raw diagnostics and detail paging; off by default |
| Independent fixed panel rectangles | Shared `HudLayout` plus actual clipped widget bounds | Drawing, manual adapters, picking and keyboard traversal agree; hidden roots have no rectangle and are Display::None/Visibility::Hidden |

Counter art, force-view identity, stacking, HQ double-click, modifier semantics,
camera controls and authoritative commands use the established implementations.
The command browser never substitutes a local occupant list for a formation
command roster. Hover hints never replace the inspected context.

## Layout, preferences and efficiency

`hud.rs` owns client-local panel geometry and visibility. Geometry uses authored
UI coordinates through the existing `UiScaleContext`; window DPI and configured
UI scale are recorded separately. Text keeps the configured scale rather than
shrinking automatically with window size. Narrow layouts switch panes first;
long content scrolls or uses existing bounded pages. The top strip wraps at
smaller widths. No empty inspector occupies the map before selection.
Geometry tests cover 1280x720 and 1920x1080 logical windows at configured scales
1, 1.25, 1.5 and 2. Native evidence covers scales 1 and 1.25 throughout, plus a
1280x720 scale-2 persistence access route. Smaller windows are not a verified
minimum; no font scale is silently reduced to fit them.

Preferences are a bounded versioned text file,
`%LOCALAPPDATA%\Project Echelon\hud-layout-v1.txt`, storing dock width and whether
the dock is open. Developer visibility, drafts and selection are not persisted.
Restore layout restores defaults. A single owned background preference write
runs only after a preference change; no live simulation reaches a worker. Tests
and captures isolate preferences with `ECH_HUD_PREFS_DIRECTORY` under ignored
`target/player-hud-v1`. Preferences are outside authoritative saves.

Session setup clears stale contextual references/readout stamps and rebuilds
retained widgets while preserving local dock preferences. Successful load remains
paused at the saved tick and retains terminal encounter outcomes. UI formatting
is gated by visibility and revision stamps. OOB summaries and formation caches
keep their existing simulation invalidation rules. Diagnostic reads use committed
state and disposable presentation caches; panel/camera changes do not submit
commands or wake simulation solvers.

## Evidence and verification

The final source was frozen for the complete verification suite and native
captures. Raw screenshots, logs, CSVs, executable copies and real saves stay
under ignored `target/player-hud-v1`; none are delivered in Git.

The neutral before/after probe uses the accepted main source as its baseline,
the same immutable map, paused tick, physical/formation/battle selection,
camera/view and window configurations. Obstruction unions occupied clipped
panel rectangles, excludes map counter faces and avoids double-counting nested
surfaces. Counts include all retained UI nodes and layout-active nodes and
buttons (positive layout size, inherited visibility and Display enabled; clipped
scroll descendants can still count). Timings are observational wall intervals,
not isolated GPU or exclusive UI CPU timings. Native probes use
framework-injected gestures/Interactions and
production handlers; they are not manual OS input tests.

The matched matrix contains 36 scenes: three selection contexts (unit,
formation and active battle), four logical-window/configured-scale combinations
(1920x1080 at 1 and 1.25; 1280x720 at 1 and 1.25), and Tactical/Formations/Macro
views. Each scene contributes 71 post-warmup samples, or 2,556 samples per build.
The Windows DPI factor is 1.5: the physical render sizes are 2880x1620 and
1920x1080 respectively. Sampling runs one debug executable at a time with no
Cargo/rustc or competing application process. Instrumentation is included in
both builds' wall intervals.

At 1280x720 the accepted baseline's automatic font-fit scale was 0.75/0.9375;
the new layout keeps the explicit configured scale 1/1.25. Window, configuration,
camera, scenario and selection match, but widget pixel sizes intentionally differ
there. The 1920x1080 comparisons match effective scale as well. These measurements
establish obstruction and widget counts; they do not establish a general speed
improvement. Frame and UI-span medians/p95s vary, and some increase.

The final suite passed these exact commands (all exit codes were zero):

| Command | Result | Wrapper wall time |
|---|---|---|
| `cargo fmt --all -- --check` | Passed | 2.503 s |
| `rustfmt --edition 2024 --check` with the 33 paths below | Passed | 0.276 s |
| `cargo check --workspace --all-targets` | Passed | 5.202 s |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed, no warnings | 0.730 s |
| `cargo test --workspace --all-targets` | 1,406 passed, 0 failed, 6 ignored | 71.051 s |
| `cargo build --workspace --all-targets` | Passed | 0.688 s |
| `cargo test -p ech_app macro -- --nocapture` | 30 passed | 1.238 s |
| `cargo test -p ech_app overview -- --nocapture` | 22 passed | 1.197 s |
| `cargo test -p ech_sim --test save_load_process external_v3_disk_process_frontline_continuation -- --ignored --nocapture` | 1 passed; disk → exit → new process → continue | 7.906 s |
| `cargo test -p ech_sim --lib -- --ignored --nocapture` | 2 V3 defence tests passed | 2.790 s |
| `cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture` | 1 passed | 0.632 s |
| `cargo run -p ech_mapgen` | Existing contract/help output passed; no map writes | 1.165 s |

<details>
<summary>Exact expanded included-file formatting command</summary>

```powershell
rustfmt --edition 2024 --check E:\Project-Echelon\crates\ech_app\src\frontline_authoring_tests.rs E:\Project-Echelon\crates\ech_app\src\frontline_integrity_tests.rs E:\Project-Echelon\crates\ech_app\src\hierarchy_toolbar_tests.rs E:\Project-Echelon\crates\ech_app\src\offensive_authoring_tests.rs E:\Project-Echelon\crates\ech_app\src\offensive_observability_tests.rs E:\Project-Echelon\crates\ech_app\src\toolbar_grouping_tests.rs E:\Project-Echelon\crates\ech_app\src\toolbar_icon_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\army_partition_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\cohesion_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\command_v13_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\defensive_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\enemy_handling_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\fallback_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\fallback_v12_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\first_playable_battle_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\formation_reserve_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\frontage_completion_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\frontage_topology_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\frontline_objective_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\headquarters_stabilisation_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\objective_hold_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_attack_override_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_breakthrough_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_execution_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_locality_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_observation_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_performance_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_planner_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_reserve_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\offensive_v3_sustained_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\operational_ownership_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\physical_frontage_tests.rs E:\Project-Echelon\crates\ech_sim\src\state\unit_duty_tests.rs
```

</details>

The six workspace ignores comprise the optional timing probe, two V3 defence
tests, the V3 river test, the V3 process test and the process-test child worker.
The four V3 tests were then explicitly run above; the child worker is invoked by
its parent process test. Existing gameplay baselines and authority assertions
were retained.

Before native capture, `cargo test -p ech_app narrow_hud_rows_keep_full_condition_and_status_in_disjoint_boxes -- --nocapture`
passed (one test). It checks dock widths 320/340/380/440 at UI scales 1/1.25/2,
full STR/ORG and status text, disjoint clipped boxes, unchanged row/page math,
authority, work and cache rebuild counts. The accompanying short gate passed
`cargo fmt --all -- --check`,
`cargo clippy -p ech_app --all-targets --all-features -- -D warnings` and
`cargo build -p ech_app`. It preserved all 199 source hashes.

The existing legal gameplay fixtures were also run from the suite-built
executables:

```powershell
target/debug/examples/defensive_encounter.exe --case=adequate --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/player-hud-v1/final/adequate.csv
target/debug/examples/defensive_encounter.exe --case=gap --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/player-hud-v1/final/gap.csv
target/debug/examples/defensive_encounter.exe --case=overextended --ticks=600 --map=map-generation/output/northern-italy-v3 --output=target/player-hud-v1/final/overextended.csv
target/debug/examples/playable_encounter.exe --ticks=600 --map=assets/scenarios/northern_italy --output=target/player-hud-v1/final/playable
target/debug/examples/frontline_objectives.exe --ticks=600 --map=assets/scenarios/northern_italy --output=target/player-hud-v1/final/objectives
python target/player-hud-v1/compare_gameplay.py target/player-hud-v1/baseline target/player-hud-v1/final
```

All six commands passed. The eight cases (playable baseline/reinforced,
objectives none/Hold/Capture, defence adequate/gap/overextended) matched accepted
main `1fb03b78836cc00ef28f5d4232b6b3fb1f7bd597`: 3,773 records with every
non-timing trace field, full canonical snapshot and work observations unchanged.
Only `tick_us` was excluded from equality. Hashes of all 199 Rust/Cargo source
files stayed fixed across the suite and fixture runs; all 33 checked V2/V3 asset
files were unchanged. V3 assets were present; none were regenerated.

Tactical map obstruction (union of clipped surfaces):

| Context | Logical window | Configured scale | Before | After |
|---|---|---|---|---|
| Unit | 1920x1080 | 1 | 35.82% | 24.48% |
| Unit | 1920x1080 | 1.25 | 49.81% | 30.24% |
| Unit | 1280x720 | 1 | 42.57% | 35.67% |
| Unit | 1280x720 | 1.25 | 58.66% | 46.58% |
| Formation | 1920x1080 | 1 | 40.59% | 24.48% |
| Formation | 1920x1080 | 1.25 | 57.22% | 30.24% |
| Formation | 1280x720 | 1 | 48.57% | 35.67% |
| Formation | 1280x720 | 1.25 | 68.89% | 46.58% |
| Battle | 1920x1080 | 1 | 59.91% | 24.48% |
| Battle | 1920x1080 | 1.25 | 78.46% | 30.24% |
| Battle | 1280x720 | 1 | 71.17% | 35.67% |
| Battle | 1280x720 | 1.25 | 84.39% | 46.58% |

Widget counts at 1920x1080, configured/effective scale 1. T/F/M denotes
Tactical/Formations/Macro. These are layout-active counts, not a count of
unclipped clickable controls. Retained nodes increase because of shared tabs
and feedback rows; consolidation does not remove every retained widget.

| Context | Retained nodes before/after | Layout-active nodes T/F/M before/after | Layout-active buttons T/F/M before/after |
|---|---|---|---|
| Unit | 1679 / 1733 | 513/357/230 / 445/289/162 | 26/26/26 / 34/34/34 |
| Formation | 1679 / 1733 | 532/376/249 / 455/299/172 | 35/35/35 / 28/28/28 |
| Battle | 1269 / 1322 | 337/293/266 / 219/175/148 | 40/40/40 / 33/33/33 |

Observed debug wall intervals for the Tactical scenes. Each cell is
`before median/p95 -> after median/p95`, in milliseconds. Frame spacing is
the interval between First schedule starts; First-to-Last is the schedule
wall span; the final column spans PostUpdate selection through UI layout.
These are instrumented wall observations, not exclusive HUD CPU timings.

| Context/window/scale | Frame spacing ms | First-to-Last ms | PostUpdate-to-layout ms |
|---|---|---|---|
| Unit 1920x1080 / 1 | 38.37/42.01 -> 35.90/38.10 | 31.67/34.44 -> 29.31/31.54 | 18.41/19.96 -> 15.79/16.98 |
| Unit 1920x1080 / 1.25 | 37.49/46.09 -> 35.40/39.70 | 31.11/38.74 -> 28.92/32.92 | 18.07/22.88 -> 15.46/18.09 |
| Unit 1280x720 / 1 | 37.18/40.68 -> 33.53/40.35 | 30.97/33.68 -> 27.47/33.08 | 17.99/20.29 -> 14.74/17.50 |
| Unit 1280x720 / 1.25 | 37.41/54.86 -> 34.07/37.30 | 30.87/44.56 -> 27.89/31.01 | 17.96/24.91 -> 14.94/17.57 |
| Formation 1920x1080 / 1 | 37.63/39.67 -> 34.91/39.17 | 31.19/33.01 -> 28.63/32.62 | 18.14/19.61 -> 15.51/18.23 |
| Formation 1920x1080 / 1.25 | 37.02/39.51 -> 34.57/38.35 | 30.74/33.06 -> 28.35/31.30 | 17.70/19.09 -> 15.31/16.81 |
| Formation 1280x720 / 1 | 37.21/40.51 -> 34.54/39.42 | 30.81/34.02 -> 28.35/32.37 | 17.88/19.95 -> 15.34/17.89 |
| Formation 1280x720 / 1.25 | 36.97/39.88 -> 34.96/41.00 | 30.75/33.39 -> 28.61/33.39 | 17.85/20.28 -> 15.35/18.17 |
| Battle 1920x1080 / 1 | 33.70/44.96 -> 30.07/34.29 | 27.81/35.88 -> 24.45/28.19 | 14.99/20.12 -> 11.88/12.98 |
| Battle 1920x1080 / 1.25 | 32.81/41.44 -> 29.31/32.75 | 27.16/32.69 -> 23.77/26.65 | 14.82/17.72 -> 11.43/12.59 |
| Battle 1280x720 / 1 | 33.27/46.02 -> 30.57/33.11 | 27.44/37.78 -> 24.80/27.19 | 14.93/20.36 -> 11.92/14.02 |
| Battle 1280x720 / 1.25 | 38.00/41.79 -> 29.59/32.05 | 30.97/34.19 -> 24.09/26.02 | 16.81/19.87 -> 11.58/12.61 |

The final reports and full 36-scene CSVs are retained locally under
`target/player-hud-v1/final/matched-{unit,formation,battle}`. The accepted
baseline and earlier complete runs are preserved separately. All matrix
processes exited successfully, used the suite-built executable, and preserved
the source manifest.

The final native checks used
`target/player-hud-v1/native-pre-gate/ech_app-tested.exe`, whose SHA-256 is
`B59594E7A617DC5F0FED0D68B8BAF2E77D0A132E697E9FE7FCF625B1780D597F`.
The complete workspace build and matched matrix used the identical executable;
all 199 source hashes remained unchanged. Each row below exited with code zero.
Except the two explicit Cargo rows, the command is that tested executable plus
the listed arguments. Capture variables point to the corresponding directory
under `target/player-hud-v1/native-pre-gate`.

| Native command arguments / capture variable | Verified production route |
|---|---|
| `--scenario=italy`, `ECH_HUD_FLOW_CAPTURE=.../frozen-flow` | 17 guarded wide/narrow checkpoints: inspection, terrain, three Developer tabs, collapse/restore, Menu, command scrolling, Save dialog and Escape |
| `--scenario=italy-encounter`, `ECH_HUD_FLOW_CAPTURE=.../flow-encounter-menu` | Same 17 checkpoints on the encounter; disabled Halt separately checks full visibility and canonical eligibility |
| `--scenario=italy`, `ECH_HUD_CARDS_CAPTURE=.../cards` | One admitted legal Army fixture produces Army + two Corps; narrow two-card pages, next/previous and actual stable-ID pointer selection |
| `--scenario=italy-objectives`, `ECH_SAVE_LOAD_PROBE=save` | Named Save through the visible Menu, disk completion at tick 105, then process exit |
| `--scenario=italy-objectives`, `ECH_SAVE_LOAD_PROBE=save` again | Existing-name Overwrite save confirmation, replacement at tick 112, then process exit |
| `cargo run -p ech_app`, `ECH_SAVE_LOAD_PROBE=load` | Separate no-argument process opens the normal main menu; Load Game / Load saved game restores the exact tick-112 checkpoint paused; ordinary Resume through tick 115 matches uninterrupted continuation |
| `--scenario=italy-objectives`, `ECH_HUD_SHORT_CAPTURE=.../short-ui2` | 1280x720 logical/UI scale 2: typed name, scroll to fully rendered Save/Close, main-menu Load, six-entry list, sixth save confirmation and explicit Escape cancel |
| `cargo run -p ech_app -- --scenario=italy-objectives`, `ECH_OBJECTIVE_CAPTURE_DIR=.../objectives` | Hold, Capture and Hold, three views, contact, manual supersession, normal OOB pick, Inspect + ordinary wheel to Front Line, cancellation and exact fresh restart |
| `--scenario=italy`, `ECH_RELOCATION_CAPTURE=.../relocation` | 13 captures: rejected preview, accepted paused plan, transit, HQ/participant arrival, partial transit and cancellation |
| `--scenario=italy`, `ECH_FORCE_PRESENTATION_CAPTURE=.../force-v2` | Existing force-view/counter renderer regression |
| `--scenario=italy-v3`, `ECH_OVERVIEW_CAPTURE=1`, `ECH_OVERVIEW_CAPTURE_DIR=.../v3-overview` | Six captures: close/dense overview, actual local breakdown, terrain-only, restored close view and named lake |
| `--scenario=italy`, `ECH_COMMAND_INPUT_CAPTURE=.../command-input-normal-sources`, `ECH_COMMAND_INPUT_NORMAL_SOURCES=1` | 23 checkpoints: original 16 physical HQ/modifier/Corps/Army/disabled-action/guarded-right gestures plus seven view/resize checks; Create Corps and Form Army use real pointer handlers |

The two hierarchy fixtures use the free independently commandable formations
112/115/130/140 and preserve Division 110's scenario opening operation. Card
fixture admission is separate from passive layout measurements. The hierarchy
pointer route verifies normal command admission, IDs, administrative parentage,
physical HQ counts, negative feedback and unchanged paused time.

Persistence runs set `ECH_SAVE_DIRECTORY=.../native-saves`,
`ECH_SAVE_LOAD_EVIDENCE_DIRECTORY=.../save-load` and
`ECH_SAVE_LOAD_PROBE_NAME=HUDContinuation`. Each primary process isolates layout
preferences with `ECH_HUD_PREFS_DIRECTORY=target/player-hud-v1/prefs/native-pre-gate-native-<route>`;
the supplemental hierarchy route uses `.../prefs/final-command-input`.
The short scale-2 route uses `.../six-saves`, containing six copies of the valid
canonical fixture, to exercise scrolling without touching player saves.
Exact expanded process arguments, environment paths, exit codes and logs are in
`native-pre-gate/native-processes.json`,
`command-input-normal-sources-result.json` and `native-gate.json`.

Strict native guards found and corrected the toolbar's bottom-edge clipping and
narrow OOB condition/status overlap. Probe routing now opens the visible Inspect
pane and uses bounded ordinary wheel input before clicking a later toolbar row.
Visible raw diagnostic text retains its original shaped-text fit assertion;
when normal local selection hides Developer, the probe proves the raw root has
zero bounds/no hit rectangle and checks the actual scrollable Local Inspector.
It does not reopen diagnostics or suppress the production focus change.
Earlier failures and complete evidence remain preserved separately.

Manual OS input remains unverified: native computer-control APIs were disabled
in this environment. The supplemental hierarchy probe's map/access/clock point
helpers retain their earlier checks, and its caption can cover part of the top
strip; toolbar clicks additionally require full viewport/clip bounds. The native
results establish framework gestures reaching production handlers, not manual
mouse/keyboard behavior on every display or a release-build speed improvement.

## Changed files

The authoritative simulation, maps, counter art, assets, save codec and filesystem transaction adapter remain
unchanged. Save/Load presentation gains bounded scrolling, and its existing
native evidence adapter uses the visible Menu/Load controls and isolated paths.

The changed files for this milestone are:

- `README.md`
- `crates/ech_app/src/camera.rs`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/combat.rs`
- `crates/ech_app/src/combat/inspector.rs`
- `crates/ech_app/src/command_cards.rs`
- `crates/ech_app/src/command_input_probe.rs`
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/diagnostics.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/frontline/contact_audit.rs`
- `crates/ech_app/src/frontline_objective.rs`
- `crates/ech_app/src/frontline_objective_probe.rs`
- `crates/ech_app/src/hud.rs`
- `crates/ech_app/src/hud_probe.rs`
- `crates/ech_app/src/hud_probe/cards.rs`
- `crates/ech_app/src/hud_probe/flow.rs`
- `crates/ech_app/src/hud_probe/short.rs`
- `crates/ech_app/src/hud_tests.rs`
- `crates/ech_app/src/macro_overview_probe.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/oob_panel.rs`
- `crates/ech_app/src/oob_panel/tests.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/operational_ui/local_inspector.rs`
- `crates/ech_app/src/operational_ui/unit_inspector.rs`
- `crates/ech_app/src/overview.rs`
- `crates/ech_app/src/relocation.rs`
- `crates/ech_app/src/relocation_probe.rs`
- `crates/ech_app/src/save_load.rs`
- `crates/ech_app/src/selection.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/ui_theme.rs`
- `crates/ech_app/src/ui_theme_input_tests.rs`
- `docs/architecture.md`
- `docs/player-hud-v1.md`
- `docs/save-load-v1.md`
