# Defensive encounter V1

## Reading the diagnostic counters

`Coverage 42/44` means 42 of 44 friendly frontage power windows meet their
required **present** combat power. A battalion's power is apportioned across a
bounded local span; it can support several windows. This is not a count of 42
physical battalions. Thin, Gap and Critical describe the remaining windows;
incoming power is reported separately from present power.

`Physical 34/44` means 34 of 44 required friendly positions have unique eligible
physical holders. One battalion cannot be the primary holder of two positions.
`incoming` means an eligible admitted movement is on its way and has not arrived.
`Empty` excludes both current holders and incoming holders, so the number of
positions still physically unoccupied is `required - occupied`, not `Empty`.
Blocked incoming orders are explicitly excluded from arriving holders.

`Reserve power available / target` compares eligible aggregate combat power
with the policy's target. The separate available/committed reserve figures are
unit counts under current command and eligibility rules. A nominal reserve
roster does not mean every reserve can immediately leave its current duty.

The reasons describe the current bounded decision:

- `NoEligibleUnit`: no candidate passed the current authority, duty and readiness
  checks. It does not establish that the formation has no other battalions.
- `DonorWouldOpenGap`: releasing the candidate would remove required coverage
  from its current responsibility.
- `RouteUnavailableWithinBudget`: the bounded search admitted no route. It is
  not proof that no route exists anywhere on the map. In the physical display,
  this is also a conservative source-level fallback when any participant is
  waiting for a route; it does not establish that every empty coordinate was
  searched. A regression demonstrates a failed 32-tick response horizon and a
  valid route found with a larger finite 160-tick horizon.

The supplied screenshot did not include a complete roster, order history or
authoritative snapshot. Its counts alone cannot establish a planning defect or
identify which battalions should move. The small encounters and traces below
provide those missing facts in reproducible cases.

## Encounter scope

Project Echelon has three small defensive encounters on the existing Northern
Italy V3 preview. They exercise the current simulation with a finite opening
script. They do not install a recurring opponent planner.

## Run and play

Build once, then choose an encounter:

```powershell
cargo build -p ech_app
cargo run -p ech_app -- --scenario=italy-v3-defence-adequate
cargo run -p ech_app -- --scenario=italy-v3-defence-gap
cargo run -p ech_app -- --scenario=italy-v3-defence-overextended
```

Sessions start paused with the Side A defensive formation selected. Space
pauses/resumes; 1–5 select the existing simulation speeds. **Restart encounter**
restores the same initial conditions. Normal selection, orders, frontline editing,
and inspectors remain available. The encounter player controls Side A. Side B
can be inspected, but player commands cannot replace its orders. The ordinary
sandbox scenarios retain their existing controls.

| Case | Side A combat battalions | Initial defensive positions | Difference |
| --- | ---: | ---: | --- |
| Adequate | 9 | 4 | Each position initially has a battalion; remaining battalions are in the rear. |
| Gap | 9 | 4 | The battalion assigned to one position starts two cells farther back. |
| Overextended | 3 | 6 | A small independent Regiment has insufficient battalions to occupy every position. |

Positions are distinct friendly cells, not shared-side edge counts. Physical
HQs are separate from the combat battalion totals. The two nine-battalion forces
use an actual Division with three three-battalion Regiments; the three-battalion
case uses an independent Regiment. No type or echelon is inferred from the
counter count.

The encounter builder submits ordinary `IssueAdvanceTo` commands to a fixed
list of Side B units at tick zero. Ordinary movement, contact, combat, capture,
retreat, and command validation then own the outcome. There is no repeated
scripted correction or camera-dependent activity. Manual Side A orders retain
normal precedence over defensive automation.

**Preserve Line** is the default and does not authorize automatic withdrawal.
**Allow local withdrawal** is a separate explicit policy choice for the existing
bounded withdrawal behavior. Manual fallback authoring and execution retain their
normal commands. The encounter script does not select withdrawal permission.
The policy gates creation of a new automatic fallback. Switching back to
Preserve Line does not cancel an already authored or executing fallback; use the
existing explicit Cancel fallback command for that lifecycle action.

## Map and rivers

V3 runtime support and documentation are checked in. Its asset package is an
existing, ignored local output at
`map-generation/output/northern-italy-v3`; it is **not** a checked-in replacement
for V2. A missing or invalid V3 package fails loading. The encounters do not
download data, regenerate terrain, fall back to V2, or modify the package.

The inspected package has 2,230 active cells, 16 macro parents, 247 canonical
river sides, a continuous 112-side Po path, and 66 unresolved optional sides.
The complete 75-file SHA256 baseline is in
[`v3-assets-before.json`](../artifacts/defensive-encounter-v1/v3-assets-before.json).
The final [after manifest](../artifacts/defensive-encounter-v1/v3-assets-after.json)
matches every file and size; the package remained unchanged.

River rendering and `ImportedRivers::river_between` use the same canonical
shared-side records. Present classes are discharge proxies; bridge state and
widths remain unknown. These records currently add no movement costs, combat
modifiers, or defensive bonuses. The authoritative scenario receives only the
existing `MicroHexMap`.

The explicit local-asset integration check uses Po side
`e:5206:5824:5207:5825`: `(2,0)` to `(3,0)`, global IDs 9614435/9619387,
class 3. It checks symmetric river queries and an explicitly unresolved side,
plans and executes ordinary movement across the Po side, and compares real
combat progression against an identical state without river queries.

```powershell
cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture
```

This test is marked ignored because the V3 package is external to the repository.
Running it explicitly fails if the package is absent. `ECH_V3_ASSET_DIR` may name
an existing package for this test; no package is generated. Ordinary CI tests
use self-contained simulation fixtures.

## Trace semantics

`build_defensive_encounter` and `observe_defensive_encounter` live in `ech_sim`.
The builder accepts the loaded map and returns stable source, formation and unit
identities plus the admitted opening commands. The observer reads retained
coverage, physical occupancy, responses, threats, active combats, unit orders
and cumulative work counters. It performs no pathfinding or replanning.

Measure decisions and arrivals separately. One simulation tick represents
15 minutes. A reinforcement decision can be immediate while its ordinary route
takes several ticks. An issued order is not proof that a gap is physically
covered. Relevant evidence includes the open interval, route destination changes,
actual unit position, and the condition of the frontage at arrival.

Work counters count deterministic operations; they are not frame times.
`SimulationWorkDiagnostics::since` yields interval deltas. Reads of retained
observations do not run solvers. Explicit route/projection queries should remain
outside any simulation-only measured window. Disposable work counters are
excluded from authoritative state equality.

The headless runner writes one CSV row per authoritative tick. Tick timings
cover `advance_one_tick` only; passive observation, index validation and CSV
writing happen afterward. `target_changes` and order changes include both
factions and HQs. Use the per-unit order facts to diagnose oscillation; a total
alone does not prove it. Normal order activation can increase a revision without
replacing the player's order.

```powershell
cargo run -p ech_sim --example defensive_encounter -- --case=gap --ticks=600 --map=map-generation/output/northern-italy-v3 --output=artifacts/defensive-encounter-v1/after/gap.csv
python tools/analyse_defensive_encounter.py artifacts/defensive-encounter-v1/before artifacts/defensive-encounter-v1/after --output=artifacts/defensive-encounter-v1/comparison.json
```

Repeat the runner with `--case=adequate` and `--case=overextended` and matching
output filenames. The before/after comparison uses an isolated pre-change
`ech_core`/`ech_sim` source snapshot with the same new encounter and trace
harness added to both versions. Existing baseline defensive code is preserved.

## Bounded fixes

The encounter work includes these bounded corrections:

- A blocked movement order was still shown as a physical incoming holder.
  The physical observation now reports the blockage and leaves the position
  unfilled. This changes the diagnostic, not the movement order or combat rules.
- A donor whose preferred subordinate span was unreachable could miss a
  reachable unassigned position in the same committed component. A second
  bounded route search now considers untried positions after the failed preferred
  search. It does not grant authority over another component or disturb manual
  orders. Each deployment reconciliation makes at most two searches per
  unassigned unit, each with at most eight distinct destinations; the second
  pass does not retry destinations from the first.
- Automatic local withdrawal now requires `AllowLocalWithdrawal`. The default
  `PreserveLine` policy retains defensive responsibility without admitting a new
  automatic fallback. The existing withdrawal algorithm remains available after
  that explicit policy choice.
- A reserve that had become the sole ready physical holder could return to the
  rear while the original holder was still routed. The release guard now protects
  the actual eligible holder, including a holder whose ordinary assignment has
  not caught up with its physical position. It waits for a ready replacement to
  be present before permitting release.

The initial standard encounter does not reproduce every defect. The narrow
failing fixtures establish the blocked-route and preferred-span fixes.
The earlier preferred-span failure log shows the donor left waiting; its printed
reachable `(0,1)` coordinate was already assigned. The strengthened final test
also excludes assigned coordinates, admits donor 50101 at `(0,2)`, and proves
that an unassigned reachable `(0,3)` position remains in the same component.
Decision and route counts are reported without claiming a general performance
improvement.

## Comparable headless evidence

Both versions ran all three cases for 600 ticks using the same existing V3
package, encounter builder, finite opening commands, development build profile
and Windows machine. The 24-logical-processor host reports AMD64 Family 25
Model 33; Rust/Cargo are 1.98.0. No task-owned build or native app ran during
the measured passes. This is one pass per case/version, not a statistical
performance study. [Setup](../artifacts/defensive-encounter-v1/measurement-setup.json)
and [complete comparison](../artifacts/defensive-encounter-v1/comparison.json)
record the inputs, timings, work and per-unit target histories.

| Case | Physical open intervals before | Physical open intervals after | First combat tick |
| --- | --- | --- | ---: |
| Adequate | `[140,176)`: 36 ticks / 9 simulated hours | None | 27 |
| Gap | Initial `[0,12)`, then `[155,192)`: 49 ticks total | Initial `[0,12)` only: 12 ticks / 3 simulated hours | 42 |
| Overextended | Persistent shortage; topology changes at ticks 42/46 | Same observed state and work | None |

Intervals are half-open: `[0,12)` includes the first 12 ticks and ends at arrival.
The gap case already admits Battalion 1003's incoming order at tick zero. It
physically reaches `(0,-3)` at tick 12; decision latency is zero, ordinary travel
time is 12 ticks. That useful delay is retained. The later empty periods caused
by premature release of Battalion 1006 are eliminated. It now stays until a
ready replacement is present, then makes a normal rear move at tick 216 in the
adequate case or tick 232 in the gap case.

The overextended opponent captures the deliberately empty positions through
ordinary advance. No combat is expected when no defender arrives. Its three
holders remain in place; after the contact boundary changes, the required
positions increase from six to eight. Final physical coverage is 3/8 with five
empty positions. At ticks 42 and 46 the trace has zero required positions while
topology changes; these samples do not establish complete coverage. Every
non-timing trace column is identical before and after for this case.

| Case | Tick median / p95 before (µs) | After (µs) | Defensive reconsiderations before → after | Defensive route searches before → after | Order replacements before → after |
| --- | ---: | ---: | ---: | ---: | ---: |
| Adequate | 9 / 2907 | 9 / 2992 | 43 → 44 | 4 → 4 | 2 → 1 |
| Gap | 9 / 2939 | 9 / 3019 | 44 → 44 | 4 → 4 | 3 → 2 |
| Overextended | 7 / 25 | 7 / 24 | 13 → 13 | 0 → 0 | 0 → 0 |

Order replacements compare changed nonempty admission times, not incidental
execution revisions. Work totals cover ticks **1–600**; encounter construction
and tick-zero command admission are excluded. The CSV's tick-zero row has zero
deltas, so its initial route work cannot be recovered from these traces. In
particular, the gap's already admitted tick-zero movement must not be mistaken
for a decision that required no planning work. All three cases have zero target/revision/replacement
changes and zero defensive reconsideration, defensive route, frontage route,
coverage repair and HQ route work during ticks 301–600, before and after.
The timing differences do not establish a general speed improvement.

Build/run commands used for the comparison, from the repository root:

```powershell
cargo build --manifest-path target/defensive-before/Cargo.toml -p ech_sim --example defensive_encounter
cargo build -p ech_sim --example defensive_encounter
# Repeat each command for adequate, gap and overextended, matching the CSV name.
target/defensive-before/target/debug/examples/defensive_encounter.exe --case=adequate --ticks=600 --map=map-generation/output/northern-italy-v3 --output=artifacts/defensive-encounter-v1/before/adequate.csv
target/debug/examples/defensive_encounter.exe --case=adequate --ticks=600 --map=map-generation/output/northern-italy-v3 --output=artifacts/defensive-encounter-v1/after/adequate.csv
```

The isolated baseline is local under ignored `target/`; its original source
hashes and exact added harness files are recorded in
[`original-source-sha256.json`](../artifacts/defensive-encounter-v1/before/original-source-sha256.json)
and [`harness-manifest.json`](../artifacts/defensive-encounter-v1/before/harness-manifest.json).
All six native headless processes exited successfully and validated movement
and combat indexes at each tick. Loaded map equality was checked at completion.

## Verification record

All required checks passed. The workspace ran **1,164 tests**: 475 app, 70 core,
two mapgen and 617 simulation. Three local V3 asset tests are ignored by the
ordinary suite; all three were then run explicitly and passed (two encounter
checks and the river check). Focused actor tests passed 3/3, encounter UI tests
4/4, and defensive UI tests 5/5. The
[complete check log](../artifacts/defensive-encounter-v1/checks/summary.log)
records commands, durations, exit codes and test totals:

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_sim defensive_encounter -- --nocapture
cargo test -p ech_sim command_authority -- --nocapture
cargo test -p ech_app defensive_encounter -- --nocapture
cargo test -p ech_app defence_ -- --nocapture
cargo test -p ech_sim defensive_encounter_italy_v3 -- --ignored --nocapture
cargo test -p ech_sim --test northern_italy_v3_rivers -- --ignored --nocapture
cargo build -p ech_app
```

Direct `rustfmt --edition 2024 --check` also passed for all 29 `include!` files;
the log contains their complete paths. `git diff --check` passed. No engine,
dependency, terrain, map-generation or combat-rule changes were made.

The local river check passed with a six-tick ordinary crossing and 24 subsequent
combat ticks exactly equal between queried and unqueried state copies. The
three-case V3 test checks 600 ticks of observed/unobserved state equality,
movement/combat indexes, map equality, settled work, real hostile capture or
combat, and physical arrival. A second V3 test checks that the actual replacement
holder stays while the original holder is routed.

All three native capture routes exited with code zero. They used the ordinary
`target/debug/ech_app.exe` from the successful build, reached ticks 322, 321 and
322 respectively at speed five, and restarted through the normal session path.
Each restart asserted exact authoritative equality with its tick-zero snapshot
and restored pause. [Native result summary](../artifacts/defensive-encounter-v1/native/summary.json).

```powershell
$env:ECH_DEFENCE_ENCOUNTER_CAPTURE='artifacts/defensive-encounter-v1/native/adequate'
& .\target\debug\ech_app.exe --scenario=italy-v3-defence-adequate
Remove-Item Env:ECH_DEFENCE_ENCOUNTER_CAPTURE
```

Repeat with `gap` and `overextended` in both arguments. The recorded automation
launched that executable with PowerShell `Start-Process -WindowStyle Hidden`,
redirected logs per case, waited for completion and recorded exit codes.

All 12 screenshots (paused, under pressure, outcome, restarted for each case)
were converted from renderer PPM to PNG and checked pixel-for-pixel before the
redundant PPMs were removed. They are 2880×1620 pixels on the host's 150% display
scale. All were visually inspected. Representative views:
[adequate battle](../artifacts/defensive-encounter-v1/native/adequate/02-under-pressure.png),
[initial incoming gap](../artifacts/defensive-encounter-v1/native/gap/01-paused.png),
[overextended outcome](../artifacts/defensive-encounter-v1/native/overextended/03-outcome.png).

The initial gap shows `Coverage 4/4`, `Physical 3/4`, `incoming 1`, which makes
the distinction above visible. The overextended outcome shows `Physical 3/8`,
five empty positions and the retained Critical/DonorWouldOpenGap warning. The
new policy and restart controls are visible. These renderer captures do not
establish manual desktop gestures; those remain on the checklist below.

The defensive actions have 32 extra pixels of clearance for the longer warning
text. The scenario's shorter `Encounter Regiment` label keeps its OOB count
readable. Refreshed captures confirm that the status line, policy buttons,
warnings, formation name and battalion count do not overlap.

## Manual checks

- Start each encounter, confirm pause and Side A selection, and restart after
  advancing. Initial unit IDs, positions, frontlines and opponent orders should
  match the previous start.
- Select a Side B counter, inspect its membership, and try a move/attack/formation
  command. It should be rejected without altering the enemy order.
- Give Side A a manual move and a queued waypoint. Defensive automation should
  preserve the queue. Inspect the gap and coverage while the battalion travels.
- Compare the four-position cases against the six-position case at normal and
  accelerated speed. Inspect warnings and actual occupants; do not equate a
  pending route with covered frontage.
- Pan and cross the micro/macro zoom threshold while paused and running; resize
  and try supported UI scales. Use the existing counter membership browsers and
  HQ selection. Check terrain-only mode and the existing debug diagnostics.
- Inspect the Po witness near `(2,0)`/`(3,0)` against the shared-side overlay.
  Its presence should not change ordinary movement or combat statistics.

## Changed files for this milestone

The complete path list, including evidence files, is in
[`changed-files.txt`](../artifacts/defensive-encounter-v1/changed-files.txt).
The earlier counter UI work remains uncommitted and preserved. `main.rs` and
`docs/architecture.md` contain changes from both milestones; the remaining
counter-only files are excluded from this list.

| Purpose | Files |
| --- | --- |
| Encounter UI, session restart and command boundary | `crates/ech_app/src/clock.rs`, `defensive.rs`, `main.rs`, `session.rs`, `simulation.rs`, `defensive_encounter_probe.rs` |
| Pure Rust actor validation and encounter builder | `crates/ech_sim/src/command_authority.rs`, `defensive_encounter.rs`, `lib.rs` |
| Physical holder, bounded route and withdrawal corrections | `crates/ech_sim/src/cohesion.rs`, `defensive.rs`, `state.rs`, `state/continuity.rs`, `state/physical_frontage.rs` |
| Focused regression and local V3 tests | `crates/ech_sim/src/defensive_encounter/tests.rs`, `state/cohesion_tests.rs`, `state/fallback_tests.rs`, `state/physical_frontage_tests.rs`, `crates/ech_sim/tests/northern_italy_v3_rivers.rs` |
| Reproducible trace and analysis | `crates/ech_sim/examples/defensive_encounter.rs`, `tools/analyse_defensive_encounter.py` |
| Documentation | `README.md`, `docs/architecture.md`, `docs/defensive-operations-v1.1.md`, `docs/operational-cohesion-v1.2.md`, `docs/prototype-scope.md`, `docs/defensive-encounter-v1.md` |
