# Project Echelon Basic Supply and Isolation v1

## Free Play national backing

[Military supply output](free-play-sustainability-v1.md) credits the country
before the hourly distribution on each fourth tick. Existing weighted paths,
national source budgets, fair sharing, refill limits, local consumption and
penalties still apply. A zero closing balance can accompany successful
deliveries. Conversely a full national reserve cannot reach an isolated unit.
UnitSupplyStatus.last_demand records the sampled request before consumption.
The current demand rate can change between distributions.

This milestone adds one abstract integer supply resource to a separately labelled
Northern Italy V3 sandbox. Existing scenarios and their saves remain supply-off.
Sources are scenario abstractions, not claims about historical infrastructure.
Cities and physical headquarters do not create supply. The existing terrain,
canonical rivers, controls, operational hierarchy and scenario victory rules are
preserved.

## Launch and five play checks

From `E:\Project-Echelon`, build and launch the supply sandbox:

```powershell
.\tools\launch_echelon.ps1 -Scenario italy-v3-supply
```

Choose **Main Menu -> Scenarios -> Developer / Legacy -> Northern Italy V3 - Supply and
Isolation Sandbox v1 -> Start Game**. The locally installed V3 package is
required; a missing package reports a reason and never substitutes V2. The new
saved ID is `italy-v3-supply-v1`; the CLI alias is `italy-v3-supply`. All sessions
start paused. The helper builds current source in a temporary C: cache instead
of the full project drive; the game uses its normal save/preferences location.
The player's existing `target/debug/ech_app.exe` is preserved. For a smaller
guided roster with separate demo saves, see the
[Battle Groups and Supply demo](battle-groups-supply-demo.md).

1. Set **Tactical**, select physical **A-I01 / UnitId 1010 at (-5,1)**, open
   **Inspect -> Condition**. Check stock **120/120**, demand **2 per 4 ticks** and
   refill limit **8**. Its authored source is **1 at (-5,1)**, output **96**, range
   **16**. Paused access is initially **pending**. Double-click its Regiment HQ
   **1190** to inspect formation **112**: **4 unique physical units**, demand
   **7/cycle** and initially **100.00% demand-weighted stock**.
2. Select **1010**, use ordinary contextual right-click on **(0,20)**, choose
   speed **5**, then **Resume**. Wait for actual arrival and stock **20 or less**,
   then **Pause**. Inspect **no friendly connection within range**, last refill
   **0**, remaining stock declining and modifiers below 100%. Stock zero leaves
   the unit alive and able to receive ordinary movement.
3. While isolated and paused, choose **Menu -> Save Game**, enter **Supply check**,
   choose **Save** (use **Overwrite save** only for that existing test name), wait
   for **Saved**, then **Close**. Record tick, stock and current order. Choose
   **Menu -> Return to Menu -> Discard battle and return -> Quit** for this separate
   test instance. Relaunch with the same command block; use **Main Menu -> Load
   Game -> Supply check -> Load saved game -> Close**. Check the same tick, stock
   and order, paused; loading grants no stock. Resume and check the next ordinary
   cycle, rather than treating connectivity as a refill promise.
4. Select **1010** and ordinary right-click **(-5,1)**. Resume at speed 5. During
   the real return, access becomes **connected** and refill resumes at **at most
   8/cycle**, with capacity **120**. Demand while moving is **4/cycle**. Pause on
   arrival; Organisation/attack modifiers recover from actual limited stock
   refill. No formation, position or control is injected for this check.
5. Choose **Menu -> Restart supply sandbox**. Check tick **0**, paused, **1010 at
   (-5,1) with 120/120**, fresh stock/cadence and cleared prior orders/selection.
   Use the same menu's **Scenarios -> Developer / Legacy -> Northern Italy V3 - River Crossing
   Sandbox v1 -> Start Game -> Replace session and Start** to check the old river-only
   option has no supply readout and retains its original river/save identity.

## Authority and balance assumptions

All amounts are whole abstract supply points. One simulation tick remains fifteen
minutes. The version-one supply cycle is four ticks, or one simulation hour.
An authored Battalion starts with 120 points; an authored physical HQ starts with
40. Runtime-created HQs start empty. Initial scenario endowments are separate from
source delivery. Existing stock belongs to stable `UnitId`, never a formation
roster, administrative parent or operational attachment.

| Unit/activity | Demand per cycle | Capacity | Maximum refill per cycle |
| --- | ---: | ---: | ---: |
| Stationary Battalion, including reserve | 2 | 120 | 8 |
| Moving Battalion | 4 | 120 | 8 |
| Engaged Battalion | 8 | 120 | 8 |
| Stationary physical HQ | 1 | 40 | 3 |
| Active physical HQ | 2 | 40 | 3 |

These are provisional balance assumptions. An HQ consumes only its own demand.
Demand is assessed once per physical on-map unit. Reparenting, attachment,
attachment expiry, formation creation and browser selection cannot duplicate a
Battalion's demand or reset its stock. Supply uses the same rules for both sides
and does not change manual order leases or introduce an AI planner.

Sources have a stable ID, authored faction, exact cell, finite output per cycle
and maximum weighted connection range. Output is disabled while a source is
captured or contested. An enemy receives neither its output nor a captured stock
windfall. Unused output expires; there is no depot stockpile, convoy or transit
simulation. Existing point objectives can target legal source cells under their
ordinary admission rules; supply does not change victory.

The new sandbox authors source **1 / Side A at (-5,1)** and source **2 / Side B
at (5,-1)**, each with **96 points/cycle and range 16**. The loaded source cells
have different terrain; symmetric rules and budgets do not imply symmetric
access footprints or a balanced historical scenario. No victory objective is
added to this existing command sandbox.

Tick order is unchanged through ordinary planning, movement/capture, contact and
combat. Supply then refreshes access from the resulting control/contest state.
On ticks 4, 8, 12, etc., it snapshots each unit's current activity, consumes
`min(stock,demand)`, resets the previous refill observation, rations that cycle's
allowance and credits capped requests exactly once. Organisation recovery follows
supply; summaries and objective observation follow recovery. Attack and planner
decisions use stock from the previous completed tick. A combat that finishes on
a cycle boundary leaves its unit under its resulting activity demand.

## Connections, rationing and depletion

Each source shares one bounded deterministic weighted reachability field across
all candidate units. Connections require traversable, friendly, uncontested
cells, including the source and recipient. Neutral, hostile, absent and water
cells cannot provide shortcuts. Destination Plains/Hills/Mountains cost 1/2/4;
canonical river classes 1/2/3 add 2/4/8 supply range weight. Unknown river sides
receive no inferred river weight. These weights are independent of tactical
combat penalties and the river movement countdown, including the class-three
12-tick crossing addition.

Connectivity is only access eligibility. Actual refill remains constrained by
source allowance, demand-weighted rationing, per-unit refill limit and remaining
capacity. Refill never exceeds the source's single per-cycle debit. Retained
integer residuals provide deterministic proportional fairness under shortage.
Each recipient selects the reachable same-faction source with least weighted
cost, then stable source ID. It does not spill shortage to a farther source.
Capped proportional water filling removes satisfied requests and redistributes
their unused share by current demand. Fractional shares are retained as signed
millionth-point debt by `(SupplySourceId, UnitId)`; residual whole points go to
the highest debt, then stable UnitId, and subtract one point from that debt.
Equal repeated shortages rotate rather than always rewarding low IDs. Each
recipient/cycle discards less than one millionth of a fractional share during
integer quantisation; whole-point conservation is exact. Residuals survive
isolation, assignment changes and saves. Defeated/off-map retained units keep
their records and receive neither demand debit nor refill.

Cutoff stops refill while remaining stock continues to cover demand. Below one
quarter of capacity, shared derived attack and Organisation recovery multipliers
decline smoothly from 100% to a bounded 50% at zero stock. The underlying combat
profiles, Strength and Organisation maxima are not edited. Depletion causes no
instant death, movement lock, Strength recovery or permanent compounded penalty.
Restored access refills at the ordinary limited rate.

Positive derived values round upward. Recovery is visibly coarse with the
existing small Organisation pulses: a base pulse of two remains two for most
fractional reductions and becomes one at 50%; a base pulse of one stays one.
The displayed multiplier itself changes smoothly. Defence power and tactical
movement/retreat/victorious-advance rules remain unchanged.

The inspector presents stock/capacity, current demand, last consumed/refill,
source/access reason and derived modifiers. Formation summaries count unique
current effective physical members, including each HQ's own demand once, and
weight each member's stock fraction by current demand. That percentage describes
stock coverage, not readiness, formation combat power or a guarantee of refill.
Inspection and camera motion never run supply fields or planners.

## Save and work boundary

Supply-enabled saves use a new bound envelope; the existing supply-off v1/v2
schemas and immutable fingerprints remain unchanged. Supply stock, cycle cadence,
rationing residuals and versioned rules are retained. Shared reachability is
derived from restored authority without delivery, opening orders or load
windfalls. Host restore independently validates the expected scenario rules and
all bounded stock/cadence/identity records before installing a session. Successful
loads start paused under the existing save adapter.

There are at most eight sources and 65,536 retained physical units. Each complete
field settles at most 16,384 nodes under the v1 policy, or 131,072 across eight
sources per rebuild. Host bounds also restrict output, capacities, demand,
range, cadence and source identity. A budget-exhausted source publishes an empty
field as a whole and withholds refill; it never publishes partially searched or
stale access. It retries when relevant control/contest changes. Pending status
is explicit before the next authoritative refresh, including after load. Source,
unit and work diagnostics are passive reads.

Fields share reachability, not per-unit routes. Control changes and changes to
hostile occupancy/active-combat targets invalidate unsafe access before delivery.
Friendly movement checks changed inputs but retains fields when no friendly
control or contest changed. The measured resident estimate counts owned stocks,
residuals, blocked cells and shared fields with conservative ordered-node
overhead. Temporary searches can push at most roughly six frontier entries per
settled node; allocator bookkeeping, immutable map/river assets and rendering are
outside that feature estimate. Supply-off ticks perform no supply timer, unit
iteration or field work.

Measurements and executed checks below distinguish pure-Rust authority, native
rendered framework input and desktop/OS input. Automated framework gestures do
not establish manual OS gestures. Raw evidence and saves remain ignored; only
tested source and this documentation are delivered.

## Measurements — 13 October 2026

Windows x64, Rust/Cargo 1.98.0, unpinned scheduling/frequency. Each headless worker
ran alone after task Cargo/native probes stopped; the player's original game
remained running. These are observations, not timing limits or release guarantees.
Debug is unoptimized with assertions enabled, debug symbols and incremental
caches disabled (`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`,
`CARGO_INCREMENTAL=0`). Release uses the ordinary optimized runtime profile;
only generated dependency build scripts enable assertions through
`CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG_ASSERTIONS=true`.

Ordinary uses the unchanged 2,230-cell V3 river sandbox, 78 physical units and two
authored sources, with an ordinary faction-authorised movement to `(0,20)`.
Larger is an explicitly authored legal radius-48 synthetic workload: 7,057
traversable cells, 1,024 physical units, eight sources (128 output each/range 60),
and mixed Plains/Hills/Mountains. It is a capacity-shortage workload, not a new
scenario or regenerated asset. Each ordinary/larger case repeats 600 ticks three
times; idle repeats 20,000 running empty-map ticks three times. Exact final
authority, deterministic work and whole-point conservation agree across repeats.

Times below are medians of repetition statistics. Supply phase is mean time per
tick for field refresh plus consumption/rationing/refill, including the initial
rebuild. Shared attack/recovery lookups and resulting existing planner work are
outside that phase timer but inside total tick time. Paired off/on tick differences
are not pure supply overhead, because supply can change subsequent game decisions.

| Profile / workload | Median tick µs | p95 tick µs | Supply phase µs/tick | Nodes / field builds | Estimated resident bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Debug ordinary off | 3.10 | 6,981.20 | 0 | 0 / 0 | 0 |
| Debug ordinary supply | 8.00 | 7,086.00 | 44.60 | 417 / 2 | 33,000 |
| Debug larger off | 3.00 | 3.20 | 0 | 0 / 0 | 0 |
| Debug larger supply | 8.30 | 3,840.10 | 1,168.38 | 21,191 / 8 | 1,492,168 |
| Debug empty idle off | 3.00 | 5.00 | 0 | 0 / 0 | 0 |
| Debug empty idle supply | 3.20 | 5.00 | 0.315 | 1 / 1 | 640 |
| Release ordinary off | 0.40 | 780.60 | 0 | 0 / 0 | 0 |
| Release ordinary supply | 0.70 | 789.30 | 4.55 | 417 / 2 | 33,000 |
| Release larger off | 0.30 | 0.30 | 0 | 0 / 0 | 0 |
| Release larger supply | 0.60 | 533.30 | 164.14 | 21,191 / 8 | 1,492,168 |
| Release empty idle off | 0.30 | 0.30 | 0 | 0 / 0 | 0 |
| Release empty idle supply | 0.40 | 0.50 | 0.061 | 1 / 1 | 640 |

Both profiles observed 59 ordinary cache-input checks but only two field builds;
larger and idle each checked/rebuilt once. Ordinary visits 11,700 consumers across
150 cycles; larger visits 153,600. Every final case reports zero pending and zero
budget-limited sources. A separate focused test deliberately exhausts a two-node
budget and proves complete-source rejection and zero refill; successful benchmarks
do not substitute for that boundary test.

The resident estimate includes the enabled state/config/source structs, stocks,
residuals, blockers and field allocations, with conservative ordered-node overhead.
It excludes transient heaps/claims/snapshot copies and allocator bookkeeping.
Compiled x64 layout is SupplyState **352 bytes**, SupplyConfig **104 bytes**,
SupplySource **24 bytes**. Supply-off has no indexed allocations/work, but the
default SupplyState still adds that fixed 352-byte GameState field. Whole-worker
reported peak working sets sampled every 20 ms were **46,952,448 bytes debug** and
**41,340,928 bytes release**; those include map loading and all workloads, not a
feature-only delta. No paused-render/GPU or OS gesture performance claim is made.

Reproduction after building with the conditions above:

```powershell
$env:CARGO_INCREMENTAL = '0'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
cargo run --target-dir target/basic-supply-v1/build-debug -p ech_sim --example supply_benchmark -- target/basic-supply-v1/evidence/supply-debug.json
$env:CARGO_PROFILE_RELEASE_BUILD_OVERRIDE_DEBUG_ASSERTIONS = 'true'
cargo run --target-dir target/basic-supply-v1/build-release-profile -p ech_sim --example supply_benchmark --release -- target/basic-supply-v1/evidence/supply-release.json
```

The executed measurement workers were the already-built isolated debug/release
example executables with those output arguments; both exited 0. Raw JSON, process
memory samples and stdout/stderr remain under ignored `target/basic-supply-v1`.

## Verification and preservation

Starting `main` was clean at `030a43d82478c304fabff41b142687e5c6432240`, with that
required ancestor verified. The root AGENTS.md was the only applicable instruction
file in the hidden/nested search. Architecture, HUD/menu/browser, Save/Load,
objectives, hierarchy, relocation and River Crossing delivery guidance were read.
No dependency/version, map asset, terrain classification, river tuning, scenario
victory or command authority changed for old scenarios.

The pre-change existing V3 measurement worker and final source worker both ran
Uncommanded, Hold and Capture and Hold three times for 600 ticks. All **1,803
per-tick canonical authority samples**, recorded work, movement/combat onset,
terminal transitions and benchmark content fingerprint match exactly. Each worker
also checks deterministic repeats, exact restart and saved same-input continuation.

All **75 V3 package files / 293,190,438 bytes** retained exact SHA256 hashes. The
player's original executable retained its hash and process **16896** stayed alive;
both original player saves retained their hashes. Task paths exclude normal saves
and preferences. No map generation was performed.

| Bound identity | Value |
| --- | --- |
| New scenario | `italy-v3-supply-v1` |
| Supply rules/config BLAKE3 | `23c096a72dee02d14959f5f2cf5fdbe199178a28502f0d5159459b17230a7bca` |
| Existing gameplay map BLAKE3 | `28306f2d83c47a9ab193acf2055df9c1c402de420f6ee7be18ada8279c4b7f95` |
| New app content BLAKE3 | `50b2bc07b0bfe878c493ff5110dd05ff187d15123736947865ed3df96d588047` |

Executed required checks, all passing with the isolated compact debug conditions:

```text
cargo fmt --all -- --check
rustfmt --edition 2024 --check <all 34 include!-loaded files>
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo build --workspace --all-targets
cargo test --workspace --all-targets
cargo run -p ech_mapgen
git diff --check
```

Workspace: **1,456 passed**, zero failures. Focused commands also passed:

| Executed command | Passed |
| --- | ---: |
| `cargo test -p ech_app supply -- --nocapture` | 3 (two V3 asset tests separately executed below) |
| `cargo test -p ech_app hud -- --nocapture` | 25 |
| `cargo test -p ech_app hierarchy -- --nocapture` | 17 |
| `cargo test -p ech_app save -- --nocapture` | 18 |
| `cargo test -p ech_app objective -- --nocapture` | 17 |
| `cargo test -p ech_app relocation -- --nocapture` | 12 |
| `cargo test -p ech_app river -- --nocapture` | 3 |
| `cargo test -p ech_app macro -- --nocapture` | 30 |
| `cargo test -p ech_app overview -- --nocapture` | 22 |
| `cargo test -p ech_sim supply -- --nocapture` | 24 unit tests plus two process/batch tests |
| `cargo test -p ech_sim rivers -- --nocapture` | 7 |

These explicit existing-package V3 regressions also passed; helpers are invoked
only by their parent tests, never blindly through an all-ignored run:

```text
cargo test -p ech_app basic_supply_v3_save_load_identity_and_legacy_environment_guard -- --ignored --nocapture
cargo test -p ech_app supply_sandbox_reuses_roster_rivers_and_restarts_fresh_paused -- --ignored --nocapture
cargo test -p ech_app river_crossing_v3_save_mid_crossing_fresh_process_continuation -- --ignored --nocapture
cargo test -p ech_app v3_playable_restore_validates_scenario_identity_and_named_target -- --ignored --nocapture
cargo test -p ech_sim --test hierarchy_save_process hierarchy_v3_rivers_corps_and_army_exit_load_in_fresh_processes -- --ignored --exact --nocapture
cargo test -p ech_sim --test save_load_process external_v3_disk_process_frontline_continuation -- --ignored --exact --nocapture
cargo test -p ech_sim --test v3_playable -- --ignored --nocapture
cargo test -p ech_sim --test v3_playable_process v3_playable_disk_exit_relaunch_same_input_continuation -- --ignored --exact --nocapture
cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture
cargo test -p ech_sim --test river_crossing_v3 v3_canonical_crossing_and_fresh_process_continuation -- --ignored --exact --nocapture
cargo test -p ech_sim --test river_crossing_v3 v3_po_attack_penalty_reuses_resolution_values -- --ignored --exact --nocapture
cargo test -p ech_sim --test river_crossing_v3 v3_native_river_command_witness_is_reachable_from_real_roster -- --ignored --exact --nocapture
```

New authority tests cover refill/capacity/shortage/conservation, fair residuals,
ordinary enemy gate capture, remaining-stock depletion, friendly recapture,
source loss/contest, freight rivers/unknowns/terrain/detours, water/hostile legality,
budget rejection, friendly-field reuse, shared real combat/estimator values,
Organisation recovery without Strength/base edits, empty runtime HQ accounting,
ad hoc attachment/expiry, off-map records, nearby nonparticipant planner wakeups,
and retained manual leases/failed-contact latches. Fresh-process isolation writers
exit at tick 160 with remaining stock; two new readers each match all 360 subsequent
ticks through depletion and ordinary restoration. App clock tests exercise the
production driver with pauses, different speed settings and frame partitions.

Native rendered evidence used framework production selection, cursor/right-click,
clock, menu/save and restart handlers; no forced positions, ownership, stock,
outcomes or ticks. At tick **194**, A-I01 arrived at `(0,20)` with **0/120 stock**,
zero refill, no connection and **50.00%** modifiers, still Active at **100 Strength /
100 Organisation**. Its isolated save is **83,547 bytes**. Normal return first
observed restored refill **8** at tick **329**, and home at **400**
with **82/120**, current stationary demand two and 100% modifiers. Restart matched
complete fresh paused authority. A separate main-menu process restored the exact
tick-194 canonical checkpoint, paused, then resumed through tick **197** equal to
uninterrupted continuation. Seven 1920x1080 captures were visually checked: stock,
source/reason, formation weighting and retained controls are visible without
overlap or clipping. These runs overlapped task tests/player activity, so their
wall times are not benchmark measurements. They do not prove desktop/OS input.
An initial capture incorrectly replaced the modal before screenshot extraction,
showing only the underlying in-game menu. The final probe waits for stable rendered
Save/Notice controls, requires visibility before activation, and captures before
the next action. Both final modal captures visibly show the name/Save/Close and
saved notice. No production camera or layout change was needed. Final native logs,
images and isolated save are under `evidence/native-final` and `saves/native-final`;
the first run was preserved separately.

Early source-integration/check/Clippy attempts failed while new APIs/tests were
unfinished and were corrected without weakening baselines or suppressing lints.
Two authority fixture assumptions were corrected: an ordinary gate leg includes
the existing eight-tick contact friction (14 total), and current loose hierarchy
has no parent 100. The first full-symbol debug build exhausted available disk;
only this task's own verified build directories were removed, then the compact
debug build passed. Default release dependency build-script execution returned
OS Access denied, including an escalated retry; the documented build-script-only
assertion profile passed without disabling OS controls or changing dependencies.
An initial process-memory helper lost the exit code; both benchmarks were rerun
with retained process handles and verified exit 0. Final source checks above
replace those failed attempts; raw logs retain them.

## Changed files and limits

This milestone changes only these 27 files:

- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/main.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/operational_ui/unit_inspector.rs`
- `crates/ech_app/src/save_load.rs`
- `crates/ech_app/src/scenario_browser_tests.rs`
- `crates/ech_app/src/scenario_catalogue.rs`
- `crates/ech_app/src/session.rs`
- `crates/ech_app/src/supply.rs`
- `crates/ech_app/src/supply_probe.rs`
- `crates/ech_sim/examples/supply_benchmark.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/persistence.rs`
- `crates/ech_sim/src/rivers.rs` (test-only fixture helper)
- `crates/ech_sim/src/scenario.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/defensive.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/offensive_reorganisation.rs`
- `crates/ech_sim/src/state/offensive_supply_tests.rs`
- `crates/ech_sim/src/state/persistence.rs`
- `crates/ech_sim/src/state/supply.rs`
- `crates/ech_sim/src/state/supply/tests.rs`
- `crates/ech_sim/src/supply.rs`
- `crates/ech_sim/tests/supply_save_process.rs`
- `docs/architecture.md`
- `docs/basic-supply-v1.md`

There is no supply overlay or permanent panel in v1. Source range/output and unit
demands are provisional, with nearest-source assignment and no farther-source
spillover. Atomic over-budget failure is conservative and may withhold otherwise
reachable refill on oversized configurations. Integer recovery rounds coarsely.
No convoys, transit time, bridges, economy, separate fuel/ammunition, historical
infrastructure inference, new AI planner, networking or migration of old scenarios
to supply are implemented. Native verification covers one 1920x1080 presentation;
existing HUD geometry/tests cover other supported sizes/scales. Manual OS gestures
remain a player playtest boundary.
