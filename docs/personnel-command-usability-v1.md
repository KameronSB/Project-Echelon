# Personnel, Commanders and Command-Assignment Usability v1

## Mainline acceptance review — 7 November 2026

The fresh audit started on clean `feat/personnel-command-usability-v1` at
`cc15add`. A verified fetch found local and remote `main` at `a171b22`, five
commits behind the feature. The completed implementation and acceptance fixes
were fast-forwarded into `main` at `6a44b77`; no new feature branch, rebase,
forced checkout or history rewrite was used. The detached historical baseline
and the other registered worktree were left intact. Primary solo work now uses
`main` by default, as recorded in the existing root `AGENTS.md`.

The personnel, commander, v6 persistence and HQ-assignment systems already
existed. The persistent **HQ ready | blocked** top-strip indicator also already
existed. It reads cached, faction-specific authoritative eligibility; intentional
roots, retained independents, logical-only nodes and unavailable HQs do not count
as ready. Its list and command admission share the existing eligibility rules.
No duplicate indicator or new personnel system was added.

The bounded acceptance fixes are:

- Clear previous-side personnel, commander and assignment text immediately on
  command-context switching, including hidden retained panels, the unit
  inspector and tooltips. Reopening the same cached unit repopulates its cleared
  personnel section. The extended switch regression failed on the old code and
  passes with this fix; selected IDs and pending commands still clear without
  mutating simulation authority.
- Show category shortages explicitly, explain that an exhausted reserve category
  does not stop other categories, distinguish rate-limited waiting from an actual
  delivery, and show the existing precise supply-connection reason when blocked.
  Blocked HQ entries explain the requirements for a legal superior. These are
  read-only presentation changes; delivery, balance and admission are unchanged.
- Add real encoded-save continuation coverage for half-person HQ casualty
  remainders, and fixed-tick full-versus-short-leadership Organisation recovery.
  Existing tests retain conversion, category conservation, fractional delivery,
  isolation, named-officer accounting, succession, legacy persistence, temporary
  groups, hierarchy expiry and manual-order preservation coverage.
- Correct the standard-startup architecture description and qualify the legacy
  Strength-recovery statement. Standard startup remains 78 physical units; only
  this personnel sandbox adds four Army/Corps HQs for 82.

Fresh verification and native acceptance results are recorded below separately
from the historical implementation evidence. Current raw evidence uses
`%TEMP%/ech-personnel-close-v1/`; the build reuses the guarded
`%TEMP%/ech-personnel-command-v1/build` directory. Test and native saves,
preferences and test artifacts use fresh task-local directories. None of the
historical native captures is treated as physical-input acceptance for this run.

### Fresh checks and native acceptance

All Cargo commands below ran in this checkout with the isolated target directory
above, Rust/Cargo 1.98.0, the pinned lockfile and existing cached dependencies.
The first baseline standard/ignored runs passed 1,582/43 tests. After the four
new tests and extended context-switch test, integrated `main` passed 1,586
standard tests and all 43 opt-in tests. The complete suite passed again on the
probe-only follow-up `3f2bffb` before publication.

| Executed command | Current result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check @includedTargets` | Passed, all 34 discovered literal include targets |
| `cargo check --workspace --all-targets --locked --offline` | Passed |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | Passed |
| `cargo test --workspace --all-targets --locked --offline` | 1,586 passed, zero failed, 43 ignored |
| `cargo test --workspace --all-targets --locked --offline -- --ignored` | 43 passed, zero failed |
| `cargo test -p ech_sim personnel --locked --offline` | 41 passed, including fractional casualty save/resume and recovery |
| `cargo test -p ech_app personnel --locked --offline` | 12 passed, one opt-in measurement ignored |
| `cargo test -p ech_sim --test personnel_command_demo --locked --offline` | Three passed on actual checked-in V2 terrain |
| `cargo test -p ech_sim battle_group --locked --offline` | 27 passed, two opt-in entries ignored; those run in the complete ignored suite |
| `cargo test -p ech_sim persistence --locked --offline` | 19 passed |
| `cargo build -p ech_app --locked --offline` | Passed |
| `cargo run -p ech_mapgen --locked --offline` | Passed; printed help, generated no maps |

The extended side-switch test was also deliberately run before its fix and
failed at the retained-label assertion. All subsequent runs pass. The current
verification logs are `final-*.log`, with pre-integration focused logs alongside
them. `final-included-files.txt` records the exact formatting targets.

The final native command was:

```powershell
$env:ECH_PERSONNEL_CAPTURE = "$env:TEMP/ech-personnel-close-v1/native-probe-final"
.\tools\launch_personnel_command.ps1 `
  -SaveDirectory "$env:TEMP/ech-personnel-close-v1/probe-final-saves" `
  -PreferenceDirectory "$env:TEMP/ech-personnel-close-v1/probe-final-prefs" -Wait
```

It built the final source and exited zero. Eleven fresh captures cover the
actual 1920x1080 and 1280x720 renderer. Production framework handlers verified
ten-officer conversion, A Division 140 assignment to Corps 102, A alert clearing,
B alert scoping to Division 240, read-only authority equality, and actual
background Save/Load with Side B retained. The original reload capture caught a
transitional HUD; the corrected probe closes the notice, waits for normal
updates, checks the populated B label/list, then captures. The
[updated personnel panel](../artifacts/personnel-command-usability-v1/2026-11-07-personnel-controls.png)
and [settled restored Side B list](../artifacts/personnel-command-usability-v1/2026-11-07-reloaded-side-b.png)
were visually inspected. All details are reachable in the scrolling dock; the
initial unit-inspector image alone does not show its below-fold personnel text.

**Physical-input acceptance remains open.** The Windows computer-use tool found
the isolated interactive game, but two capture attempts failed with
`FrameArrived timed out: timed out waiting on channel` and
`window capture timed out: timed out waiting on channel`. No mouse/keyboard
gestures are claimed. The sandbox-only and interactive diagnostic instances were
stopped by their recorded PIDs after verifying their executable paths; the final
probe exited normally. No pre-existing game process was stopped. The old
HQ1090 inspector-pointer fixture failure is still historical, not evidence of a
new personnel regression or a passed physical-picking check.

For a fresh player acceptance run, use a new PowerShell session (without probe
environment variables):

```powershell
.\tools\launch_personnel_command.ps1 `
  -SaveDirectory "$env:TEMP/ech-personnel-player-check/saves" `
  -PreferenceDirectory "$env:TEMP/ech-personnel-player-check/preferences" -Wait
```

1. Open Personnel: distinguish raw, three reserves and deployed counts; convert
   ten officers and confirm raw 600 -> 590, officers 2 -> 12. Inspect A-01's
   current/authorised counts and shortages, then isolated Battalion 1040 after
   tick four.
2. Open HQ, search and clear the filter using the keyboard, inspect a commander,
   follow superior/subordinate links, and assign Division 140 to Corps 102.
   Confirm the ready count changes from one to zero.
3. Switch sandbox control to B. Confirm selection/drafts clear and only B's
   pools and Division 240 assignment list appear. Deliberate debug inspection of
   the other side remains available; it does not grant command authority.
4. Exercise Tab, Enter/Space, Escape, scrolling and release outside the panel;
   verify these gestures do not issue map orders or accidentally unpause.
5. Save a new game, return to Menu and load it. Confirm paused Side B, unchanged
   counts/names and A's completed attachment. This physical route is the remaining
   sign-off; the automated state and rendered-framework route already pass.

### Retained UI comparison

The same opt-in `personnel_retained_ui_scale_measurement` fixture ran in the
pre-fix and current debug test executables, in before/after and reversed order.
Each run uses three repeats at 1,001, 10,001 and 20,001 physical units, 20 changed
updates and 500 unchanged updates per panel. No compiler or game process ran
during these comparisons. A small screenshot-format conversion overlapped the
first pair; the reversed pair did not overlap it. CPU frequency/scheduling were
not pinned. The pre-fix executable was retained before production edits; its
extra failing switch regression was filtered out of the measurement.

At 20,001 physical units, ranges of the two runs' median update times (ms):

| Panel | Before changed / unchanged | After changed / unchanged |
| --- | --- | --- |
| Personnel | 0.1114–0.1120 / 0.0182–0.0183 | 0.1114–0.1133 / 0.0183–0.0187 |
| Command | 0.1180–0.1198 / 0.0185–0.0187 | 0.1191–0.1411 / 0.0191–0.0193 |
| Assignment | 0.2051–0.2102 / 0.0186–0.0188 | 0.2079–0.2088 / 0.0188 |

Command's first changed-update increase did not repeat in the reversed pair.
Observed tails remain noisy; the largest current changed-update p95 at this
scale was 0.5202 ms. Every measured case retained exactly 256 entities and four
candidate/parent/child slots, with exact authority equality. These measurements
exclude layout, shaping, rendering, input latency and the explicit faction-reset
transaction. They establish neither complete-game performance nor large-world
graphical responsiveness. No simulation hot path changed, so no new headless
simulation speedup is claimed. The probe-only follow-up does not alter these
measured functions.

Raw paired data are `ui-scale-{before,after,after-repeat,before-repeat}.json` and
corresponding logs in the current task directory. Each was generated by running
the retained test executable with:

```text
personnel_ui::scale_measurements::personnel_retained_ui_scale_measurement --exact --ignored --nocapture
```

`ECH_PERSONNEL_UI_SCALE_OUTPUT` selected each fresh JSON path. The ordinary Cargo
reproduction is the opt-in command in the historical measurements below.

### Delivery files and protected data

The closure changes these files beyond the supplied `cc15add` snapshot:

```text
.gitignore
AGENTS.md
README.md
artifacts/personnel-command-usability-v1/README.md
artifacts/personnel-command-usability-v1/2026-11-07-personnel-controls.png
artifacts/personnel-command-usability-v1/2026-11-07-reloaded-side-b.png
crates/ech_app/src/operational_ui/unit_inspector.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/probe.rs
crates/ech_app/src/personnel_ui/tests.rs
crates/ech_app/src/personnel_ui/tooltips.rs
crates/ech_sim/src/state/personnel/tests.rs
docs/architecture.md
docs/personnel-command-usability-v1.md
```

All 69 current inventoried protected assets, executable, saves and preferences
retain their initial SHA256 values. No map regeneration, dependency upgrade,
balance change or further gameplay feature is included. Original feature
commits and branches are retained. Publication is a normal push of `main` to
the configured `origin`; the delivery response records its final commit and
verified local/remote relationship.

## Historical implementation record

The following audit, measurements and original delivery statements describe the
earlier feature-branch work. The mainline review above supersedes its Git status.

## Audit and safeguards

Implementation branch: `feat/personnel-command-usability-v1`, based on clean
`main` at `a171b22b4a45f2a0ae516b7977915230ac8b1cf6`. Root `AGENT.md`
redirects to `AGENTS.md`; there are no additional tracked nested instruction
files. No dependencies or pinned versions change: Bevy 0.20.0, minimum Rust
1.97.1, installed Rust/Cargo 1.98.0.

The existing running game and its build are preserved. Task builds, saves,
preferences, protected-file SHA256 inventory and raw evidence use
`%TEMP%/ech-personnel-command-v1/`. A detached checkout at `baseline/` retains
the exact base for reproducible baseline checks. At audit, E: had approximately
175 MiB free and C: approximately 155 GiB free. No map, GIS
package, existing executable or player save is regenerated or replaced.

The initial workspace check found existing battle-group UI code using Bevy's
deprecated `Button` type alias as a constructor. This is a baseline build
failure. The repair uses the existing project-owned UI compatibility boundary;
no new UI framework is introduced. Baseline and final checks are recorded below.

## Existing-system mapping and implementation sequence

1. `ech_sim::Unit` currently stores a 100-point Strength proxy; the only existing
   personnel-bearing profiles are Infantry Battalion and Headquarters. There
   are no armour, artillery, equipment-inventory or training-provider templates.
   Add opt-in typed personnel authority, finite pools and conservation around
   those actual profiles, preserving supply stock and Organisation separately.
2. Existing simultaneous combat loss budgets supply casualties. Adapt that
   transaction and the shared attack/defence strength hooks. Deliver replacements
   at fixed 15-minute ticks using current cached supply connection, with bounded
   entitlement and deterministic fair scarcity allocation.
3. The flat OOB already contains logical organic Regiments, real HQ references,
   stable formation IDs and separate operational assignments. Reuse it for
   bounded named billets and validated assignment; never duplicate a subtree or
   invent a map token for a logical grouping.
4. Extend `apply_faction_command`, retained HUD/inspectors and the scenario
   catalogue. Normal sessions have explicit faction authority. Side switching
   is a labelled sandbox operation that clears client input and selections.
5. Add a separate **Personnel and Command Sandbox v1** using unchanged checked-in
   Northern Italy V2 content, then verify persistence, gameplay, layout and
   reproducible release-mode scale measurements.

## Compatibility policy and chosen defaults

Personnel is opt-in. Existing scenarios and save envelopes v1-v5 retain their
legacy Strength and finite existing state exactly; loading them neither refills
damaged units nor adds reserves or named people. New personnel/commander state
uses a v6 side binding, following existing supply and battle-group persistence.
New command variants are appended to preserve earlier enum discriminants.
An old sandbox save with no controlled faction restores with explicit Side A;
new sandbox saves retain A or B. Scripted encounters retain their authored
player faction. This client-authority choice changes no legacy simulation state.

The initial intended establishment is 800 regulars, 80 NCOs and 20 officers
(900 people) per infantry Battalion, and 40 regulars, eight NCOs and two officers
(50 people) per physical HQ. These are configurable game defaults, not historical
claims. Logical grouping nodes have no extra personnel. A named billet refers
to one officer already present in a real container, including when shown on a
logical formation.

Conversion is immediate, lossless and typed: one raw person becomes one regular,
NCO or officer. Delivery is separate: default 2% of authorised establishment per
game hour, accumulated over 15-minute ticks with bounded credit. Automatic
conversion serves only eligible capped delivery demand after trained reserves.
Supply-enabled delivery requires an actual friendly replacement connection;
local pocket stock is insufficient. Supply-off sessions explicitly choose their
eligibility policy without enabling supply: `Blocked` disables delivery, while
`FriendlyTerritory` requires the unit's tile to be owned by its faction and
performs no connectivity search. Existing supply-off scenarios remain legacy.

The versioned leadership floor defaults to 5,000 basis points. For each physical
container, `regular_factor = actual_regular / authorised_regular` and
`leadership = floor + (1 - floor) * min(NCO_ratio, officer_ratio)`. A role with
zero authorised capacity has ratio one. Attack and defence use
`regular_factor * leadership` once, replacing the legacy Strength multiplier;
leadership also scales ordinary Organisation recovery. Full staffing retains
the prior baseline. Names, ranks, ages and ancestor HQs add no further penalty
or bonus. Equipment remains unavailable in this repository.

Each eligible quarter-hour adds `authorised_total * hourly_rate_basis_points`
credit. Whole-person entitlement divides by 40,000. Credit is capped at one
ordinary tick's increment plus 39,999; blocked units discard whole-person credit
and retain only the fractional part. A default infantry Battalion can receive
18 people per game hour; a 50-person HQ receives one per hour after fractional
accumulation. Claims share each unit's cap across personnel categories. Typed
reserves satisfy their claims first; raw conversion serves only this tick's
remaining capped eligible demand. Proportional largest-remainder allocation
retains signed fractional fairness debts for units and categories across ticks
and saves. No recipient can consume another category or receive beyond its
deficit. Combat/routing/destruction, missing connection, disabled replacement
policy and exhausted reserves have distinct status reasons.
Within each fixed tick, existing movement and combat run first, then supply,
then personnel delivery, then ordinary Organisation recovery. Thus delivery
uses the latest completed supply connection and current post-combat status;
any Organisation change remains the separate normal recovery phase.

Initial population is bounded to `u32::MAX` per faction, with wider checked pool
and ledger arithmetic. The deployed/required rollups reduce each real container
and physical HQ once through effective command ancestry; logical groups have no
extra establishment. Loading legacy v1-v5 keeps personnel disabled. Explicit
tick-zero opt-in maps the old Strength down to whole personnel without a refill;
for a 50-person HQ, an odd Strength percentage rounds down by at most one person.

Named casualties remove a rotating interval among actual officer slots, including
named slots. Surviving slot identities compact, a surviving deputy can act without
changing rank, and a vacant billet binds a remaining anonymous local officer.
No local officer means no occupant. Destruction accounts remaining personnel as
losses and releases all active names; this introduces no wounded/captured model.
Logical commands can refill vacancies from the next surviving organic personnel
container after destruction. Physical HQ appointments never migrate to a
Battalion. A single generated black `Image` asset supplies the shared portrait
handle and replaceable portrait key; no image decoder or new dependency is added.

Appointment defaults, configurable by faction, formation kind and billet in
`AppointmentRankPolicy::overrides`, are:

| Formation | Commander | Deputy / chief of staff |
| --- | --- | --- |
| Battalion | Lieutenant Colonel | Major |
| Regiment | Colonel | Lieutenant Colonel |
| Brigade | Brigadier (A), Brigadier General (B) | Colonel |
| Division | Major General | Brigadier General |
| Corps | Lieutenant General | Major General |
| Army | General | Lieutenant General |

Field Marshal is available for an authored senior appointment. These are game
defaults based on establishment, not historical claims. Losses and attachments
never change an existing identity's rank.

The existing resolver's Strength-loss budget is converted to people as
`(strength_loss * authorised_total + retained_remainder) / maximum_strength`,
clamped to personnel actually present. The remainder survives ticks and saves.
That exact total is split across current regular/NCO/officer staffing with
retained proportional rounding debt. Strength becomes the derived condition
proxy `floor(actual_total * maximum_strength / authorised_total)`; it is not
multiplied into combat a second time.

Basic training, NCO schools, officer academies, instructors, school capacity,
training duration, experience, promotions, detailed wounds/retirement, commander
traits/skill bonuses, portrait art and a recruitment market are deferred.

## Verification record

The detached-base command
`cargo test -p ech_sim -p ech_core --all-targets --locked --offline` passed
841 tests with zero failures. The separate baseline workspace check reproduced
the two existing battle-group `Button` constructor errors and deprecation
warnings. Those imports now use the retained project compatibility boundary.

Three new actual-V2 demonstration integration tests pass: finite pools and
purposeful HQs/logical organisation; conversion/assignment conservation and
read-only queries; and isolated replacement blocking plus exact v6 save/resume
through forty further ticks. The final standard workspace run passes 1,582 tests
with zero failures and 43 opt-in tests ignored. Additional opt-in verification
is recorded below. Core/sim coverage includes exact small/mass losses, category
conservation, fairness, fractional HQ delivery, blocked credit, combat/isolation
gates, derived strength and recovery, named succession and destruction,
hierarchy invariants, live assignment admission and corrupted v6 bindings.

The fixed-actor save test now uses a fixed-Side-A encounter: an integrity-valid
Side-B save is rejected and the equivalent Side-A save is accepted. Sandboxes
intentionally accept either explicit controlled side. The UI tests cover bounded
rows, read-only cached views, keyboard focus/Escape, scoped side switching and
one shared portrait image handle.

All final Cargo checks use `CARGO_TARGET_DIR=%TEMP%/ech-personnel-command-v1/build`.
Test save/preferences use task-local `ECH_SAVE_DIRECTORY` and
`ECH_HUD_PREFS_DIRECTORY`. Final regression scratch output uses
`ECH_TEST_ARTIFACT_DIRECTORY=%TEMP%/ech-personnel-command-v1/test-artifacts-final`.
Earlier runs also produced about 56 MiB of ordinary ignored test diagnostics in
the checkout's existing `target/` convention; no player assets were changed and
no existing scratch files were deleted. No protected player files are written.

| Executed command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <34 literal include! targets>` | Passed; exact resolved targets retained in `included-files.txt` |
| `cargo check --workspace --all-targets --locked --offline` | Passed |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | Passed |
| `cargo test --workspace --all-targets --locked --offline` | 1,582 passed, zero failed, 43 ignored |
| `cargo test --workspace --all-targets --locked --offline -- --ignored` | 43 passed, zero failed; existing V3 package and fresh-process continuation included |
| `cargo test -p ech_app macro --locked --offline -- --nocapture` | 31 passed, zero failed |
| `cargo test -p ech_app overview --locked --offline -- --nocapture` | 22 passed, zero failed |
| `cargo run -p ech_mapgen --locked --offline` | Passed; prints offline-tool help, writes no map assets |
| `tools/launch_personnel_command.ps1 -Wait` with the task directories below | Actual final-source native build, launch and exit 0 |

The direct include-file formatting command was executed in PowerShell as
`rustfmt --edition 2024 --check @includedTargets`, where `includedTargets` is the
34 exact paths resolved from literal `include!` invocations. Complete command
output remains in the task-root `*-final.log` files.

The opt-in V3 relabelling test was updated to expect the exact content-fingerprint
rejection after explicit sandbox faction selection became valid. It still proves
that an encounter save cannot be relabelled as a different scenario. Both
corrected actor assertions and all remaining legacy tests pass.

## Launch and playtest route

From the repository root:

```powershell
.\tools\launch_personnel_command.ps1
```

The wrapper delegates to the existing guarded build/launch helper with
`--scenario=personnel-command`. Its default build directory is
`%TEMP%/ech-personnel-command-v1/build`; saves and preferences use separate
`%LOCALAPPDATA%/Project Echelon/personnel-command-v1/saves` and `preferences`
directories. `-Menu` opens the normal scenario browser with those same isolated
locations; select **Sandbox -> Personnel and Command Sandbox v1**, choose A or B
and **Start selected scenario**. `-BuildDirectory`, `-SaveDirectory` and
`-PreferenceDirectory` can override all three task locations. `-BuildOnly`
builds without opening a game. The normal launcher and running game are retained.

The successful final native review used this wrapper with
`-SaveDirectory "$env:TEMP/ech-personnel-command-v1/native-wrapper-saves-final03"`
and `-PreferenceDirectory "$env:TEMP/ech-personnel-command-v1/native-wrapper-prefs-final03"`
and `-Wait`; `ECH_PERSONNEL_CAPTURE` directed the opt-in review probe to
`%TEMP%/ech-personnel-command-v1/native-wrapper-final-03`.

1. Start paused as A. Select Battalion **1001 (A-01)** at **(-1,0)**. Personnel
   starts at regular **480/800**, NCO **48/80**, officer **12/20**. The regular
   factor is 60%, leadership 80%, and applied attack/defence staffing factor 48%.
   The Command view shows its counted commander/deputy and real superior links.
   Division **110** contains logical Regiments **111/113/114**, each with three
   real Battalion children. Inspecting a logical Regiment opens organisation.
2. Open **Personnel**, choose quantity **10** and **To officer**. A raw changes
   from **600 to 590**, Officer reserve **2 to 12**; regular **60** and NCO **6**
   reserves are unchanged. Toggle automatic conversion and observe its explicit
   policy state. An oversized conversion is rejected without a debit.
3. Compare leadership-short Battalion **1002** at **(-2,0)**: regular **800/800**,
   NCO **8/80**, officer **2/20**, giving a 55% leadership/combat factor. Resume
   through the first supply update (tick 4, 01:00). Connected depleted units
   receive only their credited capped demand. Compare isolated Battalion
   **1040** at **(-8,6)**: **400/40/10** stays unchanged despite local stock, with
   **Isolated** replacement status.
4. Full Battalion **1003** at **(0,0)** can attack **B Battalion 2001** at
   **(1,0)** through the existing attack controls. While engaged, replacements
   are blocked and losses accumulate across all personnel categories. After
   combat, a surviving Active unit with a valid connection receives at most
   **18 people per game hour**; Routed/Defeated units remain ineligible. Personnel
   arrivals never directly restore Organisation, supply or equipment.
5. Open the **HQ** alert: A Division **140** is ready to assign to A Corps
   **102**. Inspect its commander/staffing, choose **Assign**, then that parent.
   The A ready count becomes zero. Army **101** is an intentional top-level
   root; independent Regiment **112** and Brigade **115** are retained as
   intentional independents. None is a false alert. Assignment preserves
   Division 140's three-Regiment subtree, people, identities and positions.
6. Use the explicitly labelled sandbox side controls to choose B. Selections,
   cached input and pending drafts clear. B has its own finite pools and alert
   for Division **240**; B Corps **202** is a legal parent. Inspecting A grants
   no A command authority. Ordinary faction guards also reject mixed orders.
7. Pause and use **Menu -> Save Game** with a new name. Return to the menu and
   **Load Game**. The controlled side, simulation date, identities, pools,
   staffing, allocation residuals and hierarchy are retained; loading starts
   paused and does not reissue opening orders or generate officers.

## Measured scale and presentation limits

Measurements use Windows x64/MSVC, Rust 1.98.0 and an AMD Ryzen 9 5900X with
24 logical processors. Scheduling/frequency are not pinned. The player's
original game remains running. The final headless workers ran without compiler
or task-native-probe contention. Three repeats of 120 fixed ticks use legal
nine-Battalion/three-Regiment Divisions with own HQs and bounded named records.
The feature workloads add one purposeful Corps HQ to the requested 1,000,
10,000 and 20,000 physical-unit fixtures; reported counts include that HQ.
Preparation, cloning, validation, hashing and output are excluded from tick
timing. Supply-off eligibility is explicitly Friendly Territory in these
synthetic measurement fixtures; the actual demonstration uses real supply.

Release tick median / worst-repeat p95, milliseconds:

| Physical units | Healthy idle | 5% depleted | All depleted, scarce reserves | All depleted, ample reserves |
| ---: | ---: | ---: | ---: | ---: |
| 1,001 | 0.0003 / 0.0004 | 0.0604 / 0.1507 | 0.1385 / 0.1884 | 1.1613 / 2.3181 |
| 10,001 | 0.0003 / 0.0004 | 1.3863 / 3.2639 | 1.6421 / 2.0542 | 15.9310 / 31.0517 |
| 20,001 | 0.0003 / 0.0006 | 3.1572 / 6.8648 | 3.9018 / 4.7072 | 36.5761 / 66.4438 |

These are observed costs, not machine-specific test thresholds. At 20,001,
single-tick maxima were respectively 16.70, 24.68, 50.99 and 76.55 ms. Idle
maximums include an initial existing command-graph warmup. The original baseline
and current feature-off fixtures have exactly equal authority digests at every
scale; their steady tick medians are approximately 0.3 microseconds, with
initial warmup maximums around 1.1/14.1/30.3 ms in the final feature-off run.

The explicit hierarchy-assignment transaction's median cost across the four
workloads was 2.69-3.11 ms at 1k, 34.48-36.79 ms at 10k, and 74.38-80.86 ms at
20k; the largest observed 20k mutation was 81.44 ms. Each workload has only three
mutation samples, so maxima are reported rather than a claimed robust p95.
One hundred cached inspector/alert data-query batches took median 0.055-0.086 ms,
maximum 0.088 ms; actual retained-widget work is measured separately below.

The first profile identified appointment reconciliation for regular/NCO-only
arrivals as avoidable work. The fast path now reconciles only officer recipients;
all twelve workload digests stayed exactly equal. Preliminary measurements
overlapped a native review process, so they do not establish a controlled causal
speedup percentage. The table reports later workers without that contention.
Remaining ample-refill cost is primarily readiness notifications and hierarchy
rollups. The maximum speed
with 20,000 simultaneous replacement recipients is **not established as smooth**.
The simulation still executes every original 15-minute quantum; no tick
coalescing or clock-policy change was introduced.

All-deficit profiling starts from already depleted units. It measures replacement
batches, not the initial mass casualty/destruction transaction. A physical HQ's
destruction rebuilds commander/alert indices; concentrated HQ-loss batches can
repeat that full-world work and remain unprofiled. Lost identities are retained
within the 524,288-record identity bound and existing 64 MiB save budget. At the
identity limit, further naming leaves vacancies rather than creating people.

The 100 ms process sampler observed feature peak working set 138.83 MiB and
private peak 138.23 MiB; feature-off peak working set was 54.26 MiB. These are
whole-worker observations across setup, clones and serialization, not a precise
feature-only resident-memory delta. Sampling can miss short peaks.

An additional benchmark executes the actual retained Bevy dock setup/update
functions in **debug**, with 3 repeats, 20 explicit data revisions and 500
unchanged paused updates per panel. At 20,001 physical units / 52,002 names:

| Actual retained panel | Cold open median ms | Changed-update median ms | Unchanged-update median ms |
| --- | ---: | ---: | ---: |
| Personnel | 0.387 | 0.114 | 0.019 |
| Command | 13.762 | 0.122 | 0.019 |
| Assignment | 0.496 | 0.213 | 0.019 |

Changed-update p95 was at most 0.551 ms; paused p95 at most 0.033 ms. All scales
retain 256 UI entities and four candidate, four parent and four child row slots.
Command's cold effective-child lookup is linear in OOB size; unchanged frames
do not repeat it. This excludes layout, text shaping, terrain/counter rendering
and GPU work. Large-world graphical responsiveness remains unmeasured.

The native 82-unit demo was actually launched and visually inspected at physical
1920x1080 and 1280x720. The renderer probe activates fully rendered production
controls, verifies UI-only authority equality, conversion, HQ assignment, side
switching and actual background Save/Load with Side B retained. Eleven captures
cover command names/ages/portrait/links, logical subordinates, personnel,
assignment and reachable scrolled controls. Its debug diagnostic route measured
560 post-warmup render intervals: median 35.458 ms, p95 42.673 ms, maximum
217.417 ms. These include resizing, screenshots and asynchronous persistence
while the original game runs; they are not a release FPS benchmark. Manual
operating-system mouse/keyboard gestures were not tested.

Review captures from the final successful wrapper launch:

- [Command names, shared portrait and real hierarchy links at 1280x720](../artifacts/personnel-command-usability-v1/07-command-1280x720.png).
- [Reachable personnel and sandbox controls at 1280x720](../artifacts/personnel-command-usability-v1/09-personnel-controls-1280x720.png).
- [Eligible HQ parent assignment at 1920x1080](../artifacts/personnel-command-usability-v1/06-eligible-parents-1920.png).

Raw JSON, memory samples, logs and captures remain under
`%TEMP%/ech-personnel-command-v1/`. Headless release evidence is
`personnel-performance-final.json`, `baseline-performance-after.json` and
`performance-memory-final.json`; real retained widget evidence is
`personnel-ui-scale-debug-final.json`. The curated files retain all repeated
samples; all twelve feature workload digests match the preceding clean source
version, and all feature-off digests match the original baseline.

Reproduce release observations after building, with no other task worker active:

```powershell
$env:CARGO_TARGET_DIR = "$env:TEMP/ech-personnel-command-v1/build"
cargo build -p ech_sim --release --example personnel_benchmark --example personnel_baseline_benchmark --locked --offline
& "$env:CARGO_TARGET_DIR/release/examples/personnel_benchmark.exe" "$env:TEMP/ech-personnel-command-v1/personnel-performance-final.json"
& "$env:CARGO_TARGET_DIR/release/examples/personnel_baseline_benchmark.exe" "$env:TEMP/ech-personnel-command-v1/baseline-performance-after.json"
cargo test -p ech_app personnel_retained_ui_scale_measurement --locked --offline -- --ignored --nocapture
```

The historical baseline used the same fixture and baseline example copied into
the detached `a171b22` checkout; its production source was unchanged. Resident
memory was sampled externally every 100 ms, separately from the timed tick
regions. The curated JSON and native captures are retained in
[the review evidence directory](../artifacts/personnel-command-usability-v1/README.md).

## Commit checkpoints and delivery

- `854ea71`: audit, safeguards, compatibility choices and implementation plan.
- `ed568ed`: conserved personnel, combat/replacement integration, named command
  authority, v6 migration and the actual-V2 scenario tests.
- `cbc46b9`: retained HUD, faction control, command/assignment navigation,
  integrated scenario and isolated launcher.
- `d74d111`: preserve scenario-binding regression coverage with explicit sandbox
  faction choice.
- The final review checkpoint retains benchmark sources, curated evidence and
  this report; its head hash is given in the completion response.

At the original review checkpoint the feature stayed on
`feat/personnel-command-usability-v1`; that report did not include a mainline
merge or publication. All 69 inventoried protected files retained their
SHA256 values, and the original game remained running. No engine/dependency,
map classification, GIS asset, existing save or ordinary HUD-preference change
is included.

## Changed files

Every file changed from the audited base, including the curated review evidence:

```text
.gitignore
artifacts/personnel-command-usability-v1/06-eligible-parents-1920.png
artifacts/personnel-command-usability-v1/07-command-1280x720.png
artifacts/personnel-command-usability-v1/09-personnel-controls-1280x720.png
artifacts/personnel-command-usability-v1/baseline-performance-after.json
artifacts/personnel-command-usability-v1/baseline-performance-before.json
artifacts/personnel-command-usability-v1/performance-memory-final.json
artifacts/personnel-command-usability-v1/personnel-performance-final.json
artifacts/personnel-command-usability-v1/personnel-ui-scale-debug-final.json
artifacts/personnel-command-usability-v1/README.md
crates/ech_app/src/battle_groups.rs
crates/ech_app/src/battle_groups_probe.rs
crates/ech_app/src/clock.rs
crates/ech_app/src/hud.rs
crates/ech_app/src/hud_tests.rs
crates/ech_app/src/main.rs
crates/ech_app/src/oob_panel.rs
crates/ech_app/src/operational_ui.rs
crates/ech_app/src/operational_ui/unit_inspector.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/probe.rs
crates/ech_app/src/personnel_ui/scale_measurements.rs
crates/ech_app/src/personnel_ui/tests.rs
crates/ech_app/src/personnel_ui/tooltips.rs
crates/ech_app/src/save_load.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_sim/examples/personnel_baseline_benchmark.rs
crates/ech_sim/examples/personnel_benchmark.rs
crates/ech_sim/examples/support/personnel_fixture.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/commanders.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/persistence.rs
crates/ech_sim/src/persistence/personnel_tests.rs
crates/ech_sim/src/personnel.rs
crates/ech_sim/src/personnel_command_demo.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/battle_groups.rs
crates/ech_sim/src/state/command_summaries.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/personnel.rs
crates/ech_sim/src/state/personnel/tests.rs
crates/ech_sim/src/state/personnel_command.rs
crates/ech_sim/src/state/personnel_command/tests.rs
crates/ech_sim/src/unit.rs
crates/ech_sim/tests/personnel_command_demo.rs
docs/architecture.md
docs/personnel-command-usability-v1.md
README.md
tools/launch_personnel_command.ps1
```
