# Project Echelon Supply-aware Opponent and Logistics Encounter v1

This milestone adds one **Playable** Northern Italy V3 encounter, saved as
`italy-v3-logistics-v1`, and an optional **Supply** map view. Player Side A defends
the existing mapped Piacenza point `(1,-5)` against Side B. The policy selects
commands through the existing encounter commander; ordinary movement, contact,
combat, capture and operational ownership still execute them.

The starting revision was `dee871b1`, on clean `main`. The starting source,
legacy executables/traces, immutable asset hashes and protected executable
hashes are preserved under ignored `target/logistics-encounter-v1/baseline`.
Existing executable, save and preference paths are excluded from this delivery.
No dependency or map asset changes are required.

## Isolated launch

Build from `E:\Project-Echelon` in a fresh PowerShell process:

```powershell
$env:CARGO_TARGET_DIR = 'E:/Project-Echelon/target/logistics-encounter-v1/build-debug'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
cargo build --workspace --all-targets --locked
.\tools\launch_logistics_encounter.ps1
```

Choose **Main Menu -> Scenarios -> Playable -> Northern Italy V3 - Logistics
encounter v1 -> Start selected scenario**. The session starts paused. The launch
script sets only the child game's save/preference environment to
`target/logistics-encounter-v1/saves/play` and `hud-prefs/play`; it does not alter
the caller's environment or another game process. `-Direct` selects the same
encounter with CLI alias `--scenario=italy-v3-logistics`.

The unchanged V3 package at `map-generation/output/northern-italy-v3` is
required. Missing/invalid content reports an error; there is no fallback or map
generation. The existing river-only, supply sandbox, V2, V3 Piacenza and other
catalogue entries retain their identities.

## Five player checks

Use **Tactical** for physical Battalion selection. Plain left selects one unit;
Ctrl-left toggles additional physical units. Ordinary contextual right-click
orders the selected units; friendly destinations use movement, hostile empty
destinations use advance. **Inspect -> Condition** retains stock/demand/refill.
Each check starts with **Menu -> Restart encounter** unless continuing a stated
save. The expected ticks describe the deterministic authored schedules, not
wall-clock timing or a promise after different player orders.

1. **Paused access and visibility.** Select **A Piacenza 1001 / UnitId 1001 at
   Piacenza `(1,-5)`**. Check **120/120**, stationary demand **2 per 4 ticks**,
   refill limit **8**, and initially **access pending**. Toggle **Supply** in the
   existing top strip: source **1 at `(-2,-5)`** is a known Side A abstraction;
   its label says pending before the first tick. Resume, wait for at least tick
   4 and pause: the view shows cached access. Connection does not promise refill.
   Inspecting **B Piacenza 2001 at `(4,-6)`** reveals no enemy stock/refill/source
   details. Turning Supply off clears its display without issuing orders.
2. **Legal opponent cutoff.** Fresh paused: select **A Piacenza 1009 at
   `(-1,-3)`** and order an ordinary advance to abstract Side B source **2 at
   `(5,-4)`**. Resume at speed 5. Its normal arrival/capture disables Side B
   output; the cell becomes Side A territory, and Side A gains no enemy
   production. No stock is captured. The developer trace observes actual zero
   refill and later Recovering/retain decisions for Side B; these reasons and
   enemy stock remain absent from normal UI. Its existing objective holder stays
   in place; the source raid alone still loses at tick **329**. Preserve any later manual order to
   1009: the opponent never owns a Side A participant.
3. **Legal player isolation with retained orders.** Fresh paused: select
   **1002 `(0,-7)`, 1003 `(0,-3)`, 1005 `(-2,-5)`, 1006 `(-2,-6)`,
   1007 `(-2,-7)`, 1008 `(-1,-8)`, 1009 `(-1,-3)`** and order a group advance to
   **Piacenza `(1,-5)`**. Then select **A Piacenza 1004 at `(-2,-4)`** and order
   ordinary movement to friendly **`(0,20)`**. Resume at speed 5 until its stock
   is **24 or less**, then pause. At the destination, access is **no friendly
   connection within range**, refill **0**, and the stock/modifiers have declined
   through real cycles. Supply feedback has not replaced the player's movement.
4. **Restoration and save/load during recovery.** Continue check 3. Order **1004**
   back to Side A source **`(-2,-5)`** and resume. Pause while actual refill has
   resumed and stock remains below **60**. The process fixture reaches tick
   **332**, stock **8/120**, moving demand **4**, last refill **8**. Use **Menu ->
   Save Game**, name **Logistics recovery**, **Save**, wait for **Saved**, then
   **Close**. Exit this isolated instance through the normal menu and relaunch
   the same script. **Main Menu -> Load Game -> Logistics recovery -> Load saved
   game -> Close** restores the exact saved tick, stock, order and policy timers,
   paused. Cached access is pending until a completed tick, with no load refill.
   Resume: actual limited delivery restores stock; connectivity alone never
   credits supply. Later manual orders continue to take precedence.
5. **Both outcomes and exact restart.** A fresh run with no player orders loses
   when Side B completes its **256-tick** continuous hold (observed tick **329**).
   Restart, then select **1002 through 1009** at the coordinates above, including
   **1004 `(-2,-4)`**, and issue one group advance to **Piacenza `(1,-5)`**.
   This authored defence wins at the **768-tick** deadline. Outcomes freeze
   further ticks/orders. **Restart encounter** restores tick **0**, paused,
   original units/control/stock, empty commander memory, cleared prior physical selection and Supply view, restored default player
   formation/frontline focus, and pending supply access.

## Authority, forecasts and ownership

Basic Supply v1 capacities, demand, rationing, nearest-source selection, residual
fairness, depletion arithmetic, capture disabling and canonical river weights
are unchanged. No depot, convoy, stock capture, alternate-source spillover,
retreat rule or supply rebalance is introduced. Only this encounter authors
source A **64/cycle, range 24**, at `(-2,-5)`, and source B **24/cycle, range 16**,
at `(5,-4)`. Sources describe scenario abstractions, not historical hubs.
Their locations must be present, traversable and initially friendly; actual
river-enabled approach/flanking routes are validated during construction.

One tick is fifteen minutes; the hourly supply cycle remains four ticks. The
objective is the unchanged named Piacenza binding, global cell **9609489**. Side
B needs 256 uninterrupted eligible intervals (64 hours); the deadline is 768
ticks (192 hours). Ordinary positive-strength, organised Battalion occupancy,
control, opposing occupants and combat determine the hold. Capture/hold success
on the deadline is checked before defender victory. The longer durations allow
the unchanged 120-point initial stock to decline during ordinary play.

The audit found that `estimate_friendly_attack` already reaches the shared
supply-adjusted attacker value. Enemy estimates remain the existing objective
plus six-neighbour faction-aware defence estimate. The policy adds no second
multiplier, combat formula or hidden enemy-stock query.

Own stock, demand, actual consumed/refill and access are sampled after supply at
a completed authoritative tick and retained as the next decision's inputs.
Connected shortage is explicitly possible. A forecast of exhaustion is
conditional on the last activity and delivery repeating; changed activity,
routes, rationing or control invalidate that trend. Pending and field-budget
unavailability are uncertainty, never evidence of cutoff.

New commitments prefer stocked, eligible members of the original participant
snapshot. At **25% or below** stock, a participant enters recovery; leaving
requires **50% or above**, proof of actual refill with rising stock after entry,
and a **16-tick** cooldown. Local resupply admission has at most three attempts
per exact retained local candidate/control/capacity input; changed nearby inputs
or genuine recovery permit another bounded attempt sequence. Recovering forces
can retain reserves or stop their own unengaged advance. Proven cutoff allows a bounded move to a cached nearby
friendly supplied position through the shared `ReplaceLocalMovementPlan`
command. Its complete search domain is radius two with at most 19 settled nodes;
it reuses the ordinary route/movement/entry implementation. A failed local
admission retains the prior order, and no far detour is searched. The new command
is appended to preserve legacy saved command discriminants.
Access eligibility remains separate from actual delivery. Genuine recovery
permits route/approach retries again; it never clears a failed-contact latch.

Command ownership remains the existing issued-tick/target lease plus retained
release history. Rejected admission preserves the previous order. Engaged units,
objective holders, foreign holder/coverage/operation/reserve duties, relocation
holds, later manual commands and members outside the effective roster are
excluded. Later attachments are not silently recruited. No player relocation
hold is released, and low-stock player feedback grants no automatic authority.
Repeated identical owned orders are retained rather than rewritten.

## Presentation and persistence

Supply is an optional button in the existing top strip, enabled for supply
sessions; other sessions show disabled **Supply: n/a**. Batched markers show cached known-faction unit access and source
status. Pending and unavailable have distinct colours/text; the small key says
access is not guaranteed refill. Stock/demand/refill remain contextual inspector
data. A player-faction session filters enemy supply details even if ordinary
enemy counters are visible; open sandboxes retain their existing actor boundary.
Normal UI shows objective facts, never developer commander reasons.

The view rebuilds only on relevant simulation/input/visibility changes. Camera
motion projects at most eight cached source labels; it runs no supply field,
route query, planner or authoritative command. Toggling/idle viewing leaves
authority and work unchanged.

The pure-Rust logistics policy is separately versioned/opted in. A new
`ECHSAVE1` envelope version **4** carries retained completed observations, unit
modes, cooldowns, recovery proof, local intent and bounded developer decisions.
The legacy commander layout and v1/v2/v3 encodings remain unchanged. Existing
leases, retries, manual releases and physical UnitId stock continue to use their
existing records. Attachments/expiry neither transfer nor reset stock.

Decode and host restore validate bounds, policy/roster/tick relationships and
exact own stock/cycle observations without routing or planning. The app binds
the new saved identity to the immutable package, canonical rivers, authored
source configuration, objective rules and policy fingerprint. Supply-only or
legacy saves cannot acquire the new policy; logistics saves cannot be loaded as
an old scenario. Successful installation remains paused. Cold derived access
caches cannot replace the policy's retained completed observations.

## Work bounds and evidence

The policy has at most 64 original participants, 19 local cells per cutoff
candidate within radius two, three admitted command requests per decision and
the existing bounded last-128 histories. Local candidates read shared fields;
there is no global transport search. The existing destination executor still
owns route work. Source-field node budgets and complete budget rejection remain
Basic Supply v1. Passive diagnostics separately record decision/observation
cost, candidates, commands, retained orders, resupply routes and route nodes.

The functional tests demonstrate connected rationing, pending/budget uncertainty,
retained/manual orders, protected holders and relocation holds, effective
membership changes and eligible reserve selection. The authored legal-neck
fixture uses an ordinary Side A capture/withdrawal and existing Side B local
movement: cutoff persists through tick **185**, recovery orders occur at
**209**, actual refill resumes at **216**, B2004 exits recovery at **241**, and
that same previously recovered participant accepts a new commitment at **341**.
No runtime stock, position, control or result injection supplies this sequence.
A far detour that ordinary routing could find is rejected by local admission
within 19 nodes without replacing the previous order.

Fresh-process recovery workers save the neck at tick 216 and compare **200**
continuation samples after loading. The V3 player-restoration fixture saves
A1004 at tick 332, stock 8 with actual refill 8, and compares **140** continuation
samples in fresh readers. Loading remains paused; a cold pending field does not
change the next policy decision. Both terminal outcomes and exact fresh restart
are tested through ordinary commands.

## Final measurements

Each of six on/off workloads repeats three times with exact authority/work
digests and supply conservation checks. Debug/release digests and work agree for
all **18** sample pairs. The ordinary map has **2,230 cells, 20 units, 2 sources**;
the larger legal synthetic workload has **7,057 cells, 1,024 units, 8 sources**.
Additional large-workload units start outside the local objective neighbourhood.
The source-cut pair issues the same validated A1009 advance to `(5,-4)` at tick
zero. Supply rules, units, source configurations, stocks, controls and rivers are
identical within each pair; only the fresh opt-in policy differs.

Values below are medians across three repetitions, in microseconds. Tick p95 is
the median of each repetition's p95. Measurements include active ticks only,
excluding frozen terminal no-ops and digest/output time.

| Profile / workload | Policy off tick median / p95 | Policy on tick median / p95 | On full decision | On observation per tick |
| --- | ---: | ---: | ---: | ---: |
| Debug ordinary V3 | 22.3 / 197.9 | 76.2 / 248.5 | 4,992.123 | 9.616 |
| Debug source cutoff | 22.4 / 5,889.7 | 201.8 / 5,942.3 | 5,005.135 | 131.428 |
| Debug larger legal | 18.3 / 3,571.0 | 83.4 / 3,604.4 | 5,296.653 | 19.784 |
| Release ordinary V3 | 1.8 / 20.4 | 5.5 / 23.4 | 588.349 | 0.744 |
| Release source cutoff | 1.8 / 657.2 | 17.5 / 717.4 | 599.880 | 11.293 |
| Release larger legal | 1.9 / 447.2 | 8.4 / 439.8 | 601.391 | 1.938 |

The full decision timer includes existing contact/routing command admission;
observation records the completed input snapshot and local candidates. Policy
on/off trajectories and terminal ticks differ, so paired timings are not a pure
policy overhead estimate. These machine observations are not timing limits.

| Workload | Field nodes / complete builds (off = on) | Movement queries / nodes (off = on) | On decisions / commands | Supply / enabled-policy resident estimate, bytes |
| --- | ---: | ---: | ---: | ---: |
| Ordinary V3 | 2,674 / 8 | 13 / 23,637 | 83 / 11 | 45,592 / 18,440 |
| Source cutoff | 5,377 / 18 | 13 / 23,640 | 83 / 11 | 25,112 / 21,432 |
| Larger legal | 103,544 / 32 | 6 / 42,342 | 117 / 6 | 1,790,536 / 26,072 |

The cut-source workload examines 22,914 bounded local candidate cells across the
run. With all Side B production captured it admits no resupply route; the legal
neck fixture proves successful local resupply separately. Retained ordinary
orders are 51/53/20 with the policy on, versus 45/48/11 off, in the three workloads.
The fixed `Option<LogisticsCommanderState>` occupies **216 bytes** even when off;
zero off allocation diagnostics do not mean zero inline memory. Compiled
`GameState` is 4,024 bytes and `SupplyState` 352 bytes. Resident estimates exclude
transient allocations and the renderer. External 20-ms whole-worker sampling
records peaks **34,312,192 bytes debug**, **27,348,992 bytes release**, with worker
durations 17.350/2.250 seconds. These include map loading and all workloads, are
not feature-only deltas, and can miss short peaks.

The final native renderer run exits **0**, with 13 visually inspected captures.
Supply off (60 paused frames) has median/p95 **25.290/29.573 ms**; on (120) has
**25.076/27.095 ms**. These whole-frame intervals include renderer, OS and other
applications, including the user's existing game. Across all 180 frames, field
nodes/builds remain **669/2**, view unit visits/rebuilds **60/3**, and authority,
orders and caches remain unchanged. A separate 120-frame framework test proves
zero redundant `Changed<Node>` updates for the Supply widgets.

Native evidence drives retained framework interactions through production menu,
selection, Supply, Save/Load, Resume and Restart handlers. It saves **46,839
bytes** at tick 4, loads exact authority paused, resumes to the same tick-7 state,
and restores exact fresh tick-0 authority. It does not claim OS mouse/keyboard
gesture testing. The five checks above remain the exact manual input procedure.
Screenshots verify full terrain, unclipped widgets, pending/connected wording,
enemy detail filtering and save/load notices.

Evidence is deliberately ignored and task-owned:
`target/logistics-encounter-v1/evidence/logistics-{debug,release}.json`, process
memory records, `logistics-summary.json`, process-test logs, native captures and
the final verification logs. No build dumps, saves, preferences or evidence are
staged in Git.

## Executed verification

All final commands below completed with exit **0**, with the isolated target
and per-process save, preference, temporary and test-artifact directories. No
normal `target/basic-supply-v1`, executable, save or preference path is used.

```powershell
cargo fmt --all -- --check
rustfmt --edition 2024 --check @taskIncludes
cargo check --workspace --all-targets --locked
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo build --workspace --all-targets --locked
cargo test --workspace --all-targets --locked
cargo test --workspace --all-targets --locked -- --ignored --nocapture
cargo test -p ech_app macro --locked -- --nocapture
cargo test -p ech_app overview --locked -- --nocapture
cargo run -p ech_mapgen --locked
```

The complete suite uses child-process variables `CARGO_TARGET_DIR` as in the
launch recipe, `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`,
`CARGO_INCREMENTAL=0`, and task-owned `ECH_TEST_ARTIFACT_DIRECTORY`,
`ECH_SAVE_DIRECTORY`, `ECH_HUD_PREFS_DIRECTORY`, `TEMP` and `TMP`. Exact resolved
paths and invocation logs are retained in the ignored verification script and
`checks` directory. The focused simulation commands were:

```powershell
cargo test -p ech_sim --lib playable_encounter --target-dir target/logistics-encounter-v1/build-debug -- --nocapture
cargo clippy -p ech_sim --all-targets --all-features --target-dir target/logistics-encounter-v1/build-debug -- -D warnings
```

Benchmark builds/runs also completed with exit 0. Debug uses the above profile
variables. Release uses `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_RELEASE_DEBUG=0`
and `CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG_ASSERTIONS=true` only in its
build child: the last setting affects dependency build scripts, not the normal
optimised runtime.

```powershell
cargo build --target-dir target/logistics-encounter-v1/build-debug -p ech_sim --example logistics_benchmark --example logistics_encounter --test logistics_encounter_v3 --test logistics_save_process
cargo build --target-dir target/logistics-encounter-v1/build-release -p ech_sim --example logistics_benchmark --release
target/logistics-encounter-v1/build-debug/debug/examples/logistics_benchmark.exe target/logistics-encounter-v1/evidence/logistics-debug.json
target/logistics-encounter-v1/build-release/release/examples/logistics_benchmark.exe target/logistics-encounter-v1/evidence/logistics-release.json
```

The final old-save comparison command was:

```powershell
cargo run --manifest-path target/logistics-encounter-v1/compat-final/Cargo.toml -p ech_sim --example wire_compatibility --locked
```

Its per-process `ECH_COMPAT_PROJECT_ROOT`, `ECH_COMPAT_OUTPUT` and
`ECH_COMPAT_BASELINE` point respectively at this repository, task `final/wire`
and task `baseline/wire`. The starting source snapshot generated the original
blobs under the same inputs. The final native run starts the isolated built
`ech_app.exe` from the Main Menu with opt-in `ECH_SUPPLY_VIEW_CAPTURE` and
task-owned saves/preferences, and exercises the catalogue path above.

`@taskIncludes` contains the 34 resolved Rust `include!` targets, recorded in
`checks/included-files.txt`; direct formatting passed for all of them. The main
suite passes **1,480 tests**, zero failures, 38 opt-in entries ignored. The
explicit opt-in run passes **38 entries**, including worker entry points invoked
by their parent process tests. Macro/overview filters pass **30/22** tests.
Supply, HUD/input, Corps/Army, objectives, relocation, saves, river and V2/V3
regressions are included without weakening their baselines. The mapgen binary
prints its synthetic contracts and does not regenerate assets. Focused encounter
tests also pass **27 tests** with the child worker ignored, and strict simulation
Clippy passes independently.

Initial verification exposed an unsupported-save-version assertion that now
needed to reject version 5, and a test query type requiring a named alias under
strict Clippy. Both were corrected and the full final suite rerun. An earlier
build ran out of disk after duplicate task-owned debug symbol/incremental
profiles; only verified task-owned incremental and `.pdb` paths were removed,
then debug symbols/incremental were disabled for these child builds. No cleanup
occurred outside this task. The final checks above supersede those failed runs.

The starting v1/v2/v3 save envelopes are **byte-identical** under final code;
each old blob restores and matches 80 canonical continuation ticks. This probe
uses ignored source snapshots and `wire_compatibility.rs`, not a production
dependency. The 24 immutable runtime asset hashes and two protected executable
hashes match their starting values.

The checked-in launcher itself was tested with its exact default invocation
`& ./tools/launch_logistics_encounter.ps1`, without `-Direct`. Its child started
at the Main Menu, used `saves/play` and `hud-prefs/play`, completed all native
probe assertions, and exited **0** with a retained process handle. Evidence is
in task `native/launcher-menu`. The existing test-save collision guard passed;
no previous save was overwritten. This second launch establishes the delivered
menu path; the quiet frame measurements above come from `supply-view-native02`.

Starting legacy V2 encounter, frontline-objective and V3 defensive traces also
match final authority/work exactly: **5,743 rows across eight cases**, plus five
non-timing summaries. Only row `tick_us` and summary tick max/median/p95 timing
fields are excluded; orders, positions, thresholds, decisions, outcomes and work
are preserved. Commands below all exited 0, followed by the comparator:

```powershell
target/logistics-encounter-v1/build-debug/debug/examples/playable_encounter.exe --map=assets/scenarios/northern_italy --ticks=600 --case=all --output=target/logistics-encounter-v1/final/encounter
target/logistics-encounter-v1/build-debug/debug/examples/frontline_objectives.exe --map=assets/scenarios/northern_italy --ticks=600 --case=all --output=target/logistics-encounter-v1/final/objectives
target/logistics-encounter-v1/build-debug/debug/examples/defensive_encounter.exe --map=map-generation/output/northern-italy-v3 --ticks=600 --case=adequate --output=target/logistics-encounter-v1/final/defence-adequate.csv
target/logistics-encounter-v1/build-debug/debug/examples/defensive_encounter.exe --map=map-generation/output/northern-italy-v3 --ticks=600 --case=gap --output=target/logistics-encounter-v1/final/defence-gap.csv
target/logistics-encounter-v1/build-debug/debug/examples/defensive_encounter.exe --map=map-generation/output/northern-italy-v3 --ticks=600 --case=overextended --output=target/logistics-encounter-v1/final/defence-overextended.csv
python target/logistics-encounter-v1/final/compare_legacy.py
```

The exact comparator proof is `final/legacy-authority-comparison.json`. The
legacy encounter still ends at ticks 84/81 for baseline/reinforced; objective and
defensive schedules retain their original 600-tick traces. No baseline is
rewritten.

## Changed-file inventory

The following 38 files comprise this milestone; the starting tree was clean.

```text
README.md
crates/ech_app/src/hud.rs
crates/ech_app/src/hud_tests.rs
crates/ech_app/src/main.rs
crates/ech_app/src/operational_ui.rs
crates/ech_app/src/operational_ui/unit_inspector.rs
crates/ech_app/src/save_load.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue.rs
crates/ech_app/src/session.rs
crates/ech_app/src/supply.rs
crates/ech_app/src/supply_view.rs
crates/ech_app/src/supply_view_probe.rs
crates/ech_sim/examples/logistics_benchmark.rs
crates/ech_sim/examples/logistics_encounter.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/logistics_encounter.rs
crates/ech_sim/src/movement.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/persistence.rs
crates/ech_sim/src/playable_encounter.rs
crates/ech_sim/src/playable_encounter/logistics_policy.rs
crates/ech_sim/src/playable_encounter/logistics_policy/tests.rs
crates/ech_sim/src/playable_encounter/tests.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/v3_playable.rs
crates/ech_sim/tests/hierarchy_save_process.rs
crates/ech_sim/tests/logistics_encounter_v3.rs
crates/ech_sim/tests/logistics_save_process.rs
crates/ech_sim/tests/river_crossing_v3.rs
crates/ech_sim/tests/save_load_process.rs
crates/ech_sim/tests/supply_save_process.rs
crates/ech_sim/tests/v3_playable_process.rs
docs/architecture.md
docs/logistics-encounter-v1.md
tools/launch_logistics_encounter.ps1
```
