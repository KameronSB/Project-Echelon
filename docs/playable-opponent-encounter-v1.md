# Playable Opponent Encounter v1

Project Echelon's bounded objective encounter uses the checked-in Northern Italy
V2 map and the accepted Formation Relocation and Deployment v1 controls. The
ordinary `italy` sandbox and the three V3 defensive regression encounters remain
separate scenarios.

## Launch and play

From the repository root:

```powershell
cargo run -p ech_app -- --scenario=italy-encounter
```

The menu also offers **Northern Italy V2 - Objective encounter**. The scenario
starts paused with Side A's actual 1st Infantry Division selected. A gold ring
and **OBJECTIVE** label mark `(0,-3)`. The panel shows the requirement, time
remaining, current uninterrupted enemy hold and the terminal reason.

1. Read the objective and press **Resume**. **Pause** or Space stops tick delivery;
   **1** through **5** select the existing speeds.
2. Use ordinary physical Battalion selection and right-click orders to reinforce
   the objective. Formation selection retains the existing **Reposition Formation**,
   destination, facing and **Confirm** workflow. Relocation requires friendly
   territory; hostile targets use ordinary advance/attack.
3. Inspect the explained **VICTORY** or **DEFEAT**. **Restart encounter** returns to
   the same paused initial formation, units, ownership, objective and AI memory.

Append `--encounter-limit-ticks=192` to choose a 48-hour deadline. The argument
accepts a positive integer tick count; the normal default is 384. No capture
environment variable, diagnostic tool or source edit is required to play.

## Rules fixed before implementation

The player is Side A, defending one explicit objective. Side B must capture it
through ordinary movement/combat and continuously hold it for 16 simulation
ticks (four simulated hours). The default deadline is 384 ticks (four simulated
days); encounter configuration supplies both durations.

Objective eligibility is sampled after ordinary movement, combat and recovery at
each authoritative tick. Side B must control the objective, have at least one
active, positive-Strength, organised combat Battalion physically occupying it,
have no opposing physical occupant there, and have no active combat targeting
the objective. HQs and presentation aggregates never qualify. Loss of any
condition resets the hold. A first eligible sample starts the interval at zero;
16 subsequent uninterrupted tick intervals complete it. Success is tested before
the deadline, so completing the hold on the deadline wins for Side B. Otherwise
the deadline wins for Side A. The terminal result freezes authoritative time and
further command admission until a fresh encounter is loaded.

No capture or result is forced by a script, screenshot request, render frame or
wall-clock timer. Pausing and speed affect tick delivery only.

## Existing player order contract

Use normal selection and commands from [the current input contract](command-input-compatibility-v1.md).
Formation relocation retains [its existing ownership contract](formation-relocation-v1.md):
completed relocation holds remain owned until **Cancel relocation** or an
accepted manual order supersedes the affected participants. A rejected order
retains their ownership. The opponent has no authority to release Side A holds.
Viewing an enemy formation grants no command authority.

## Commander and continuation boundary

The encounter builds two real standard Infantry Divisions through the existing
`add_standard_division` builder: three actual Regiments of three Battalions each,
with one physical Division HQ per side. Their stable IDs and explicit placements
are encounter configuration. No extra HQ or presentation formation is created.
The builder installs neither the V3 opening script nor sandbox frontage orders.

The pure-Rust commander first observes and prepares, then delegates ordinary
`IssueAdvanceTo` commands to the existing destination/contact executor. That
executor owns route search, capacity checks, movement, adjacent combat and
capture. The commander never writes position, control or combat attributes.

Version-one policy uses an eight-tick decision cadence, with changed observed
inputs eligible for reconsideration after at least four ticks. Three fixed local
approach cells and stable UnitId order bound candidate selection. A decision
submits at most three commands and therefore at most three initial route queries.
These reuse the destination engine's unbounded time horizon over the finite
loaded map; this is a query-count bound, not a new per-query node budget. The
existing executor's subsequent work is measured separately. There is no commander
route search during UI observation.

The opening commitment is three Battalions. Available reserves can expand it to
six when known local opposition increases or actual estimated defence exceeds
the immediate attack estimate. Three further Battalions remain uncommitted.
Below-half readiness in the committed group causes regrouping; readiness uses
the existing combat eligibility and a 40% Organisation policy threshold.
At least four known organised local defenders also cause conservative regrouping
when their existing estimated defence power exceeds the immediate attack estimate.
Regrouping stops still-owned unengaged movement through ordinary clear commands;
ongoing combat retains its existing resolution. It creates no withdrawal or
recovery rule.

No progress for 32 ticks allows a bounded alternate approach when the objective
is not in combat. Advance/alternate replacements have an eight-tick minimum;
safety regrouping or holding can clear owned movement at the next eligible
reconsideration. Rejected attempts back off for 24 ticks. Per-unit attempts
(including successful staging commands) and approach changes are capped at three.
Resumption after a regrouping cause clears waits at least 16 ticks. Exhaustion
means an explicit waiting state, not a claim of global unreachability. A captured
objective changes intent to holding and stops further unengaged commitments.

Enemy observation uses the existing faction-aware strength estimator at exactly
the objective and its six neighbours. This is declared exact local sandbox
intelligence, including the estimator's existing treatment of active defenders;
it is not a new fog-of-war system. Ordinary route admission retains its existing
authoritative map/occupancy knowledge along routes; the commander does not read
enemy combat attributes outside the declared local estimator queries. The fixed friendly participant snapshot
supplies readiness, positions, availability and order state. Effective membership
is checked before command admission; later attachments are not silently added.
No camera, visibility, zoom, render-frame or wall-clock input enters decisions.

Accepted order identity and external supersession are retained separately from
retry history. Natural destination status revisions do not lose AI ownership;
rejected commands do not replace it. Later admitted manual commands release only
their accepted participants, including a same-tick replacement and a formation
relocation. The commander cannot acquire Side A command authority.

`EncounterState` is a normal authoritative `GameState` field and participates in
clone/equality continuation. Its configuration, timer, terminal result, policy
version, observations, roster, intent, ownership, retry inputs and bounded last
128 decisions support serde. Disposable work counters use the existing
diagnostics facility and never control decisions. This extends existing domain
records; it does not add a save-file or networking framework.

The app retains the established session reload boundary for restart, including
the pending command queue, clock accumulator, selection, relocation preview and
presentation caches. A terminal simulation refuses further commands with
`EncounterFinished`, advances no more ticks, and stops an in-progress speed batch
at the outcome tick. Normal UI shows objective facts only. Detailed observations,
intentions, reasons and admitted command feedback remain in the optional trace.

## Verification baseline

Before implementation, the clean working tree was
`e66eec4fe3de3be3e351d6d378c29b280e616849`. Only the root `AGENTS.md` applies to
the source tree. Existing architecture, command authority, movement, combat,
offensive/defensive, session, relocation and current input/force presentation
documentation and implementation were inspected.

All three existing V3 encounters ran for 600 ticks before edits. Their 1,803
non-timing CSV rows exactly matched the accepted relocation baseline. The final
`(required, occupied, incoming, empty)` values were `(4,4,0,0)` for Adequate and
Gap and `(8,3,0,5)` for Overextended. The task-owned baseline executable, logs,
CSVs, source revision and V3 asset hashes are under
`target/playable-opponent/baseline/`.

## Authoritative encounter evidence

The final headless example loads the same checked-in V2 package as the normal
application. All intervention inputs pass `apply_faction_command(SideA, ...)`.
It validates combat, movement and destination indexes after every tick, checks
map equality, and repeats each fixed-input run with exact decision/state/work
equality. Fresh construction is exactly equal to the initial authoritative state.

| Run | Ordinary player input | First combat | Capture | Result |
| --- | --- | ---: | ---: | --- |
| Baseline | None | 36 | 68 | Side B victory at 84, after 16 full hold intervals |
| Reinforced | Tick 8: group advance of 1002–1004 toward `(0,-3)` | 37 | 65 | Side B victory at 81 |
| Fortified | Tick 0: group advance of 1002–1009 toward `(0,-3)` | None | None | Side A victory at the default deadline, 384 |

The reinforced comparison demonstrates adaptation, not improved defender
performance. At comparison tick 25, the baseline's last decision at 21 remains
Advance with one known defender/power 10. The reinforced run's new decision at
25 observes two/power 20 and commits reserves 2004, 2005 and 2006 through three
accepted ordinary advance commands. That larger commitment captures sooner in
this case. The fortified run reaches Regroup at tick 39: six known defenders,
defence power 60 versus actual immediate attack estimate 26. Three ordinary
clear commands stop its unengaged routes; no later attack or capture is forced.

| Run | Decisions / AI commands | Retained equivalent orders | All movement searches / visited nodes | Tick median / p95 (µs) |
| --- | ---: | ---: | ---: | ---: |
| Baseline | 13 / 6 | 11 | 6 / 12,846 | 73.5 / 503 |
| Reinforced | 16 / 11 | 41 | 17 / 33,647 | 113 / 31,493 |
| Fortified | 53 / 10 | 30 | 22 / 39,413 | 87 / 231 |

All decisions obey the three-command bound. Movement work includes the declared
player command and ordinary execution; it must not be mistaken for AI command
count. Timings measure `advance_one_tick` only, including AI admission within
ticks but excluding external player admission, passive reads, file writes and
index validation. Runs use the same debug profile/machine and pinned dependencies;
no compiler or native app was running at the measurement start. These are single
sequential passes plus exact determinism repetitions, not a speedup claim.

The final unchanged V3 runs also passed all 1,803 non-timing snapshot comparisons.
Their work counters match the baseline exactly. Timings varied upward in this
single final pass; no performance improvement or machine-independent timing
bound is claimed. All eight checked-in V2 files and 75 existing local V3 files
retain identical paths, sizes and SHA256 hashes. No map generation was run.

Durable evidence: [authoritative results and exact adaptation](../artifacts/playable-opponent-encounter-v1/authoritative-results.json),
[unchanged V3 comparison](../artifacts/playable-opponent-encounter-v1/v3-comparison.json),
and [headless commands/exit codes](../artifacts/playable-opponent-encounter-v1/commands.json).
Full JSONL, CSV, timing samples and tested source hashes remain under
`target/playable-opponent/final/`.

## Native application evidence

All three runs used the normal `--scenario=italy-encounter` session and rendered
application. The final executable produced the same baseline defeat at tick 84,
reinforced defeat at tick 81 and fortified victory at tick 384 as the authoritative
comparison. Ordinary movement and combat produced the baseline contact and
capture. Each run then pressed the rendered **Restart encounter** button and
asserted exact initial `GameState` equality, paused tick zero and an empty pending
command queue. The objective panel and terminal clock agree at the outcome frame.

The opt-in evidence probe supplied **framework pointer events** for the rendered
speed, Resume and Restart controls. The reinforced and fortified interventions
were ordinary commands inserted into the application's existing `CommandQueue`
at ticks 8 and 0 respectively, with faction-authorised admission recorded. These
were **not manual OS gestures**. No tick, position, strength, ownership, combat
result or outcome was injected. The production clock delivered the simulation
ticks. Evidence automation is optional and is not required for normal play.

Screenshots: [paused objective](../artifacts/playable-opponent-encounter-v1/01-paused.png),
[ordinary contact](../artifacts/playable-opponent-encounter-v1/02-contact.png),
[captured objective hold](../artifacts/playable-opponent-encounter-v1/03-objective-hold.png),
[defeat](../artifacts/playable-opponent-encounter-v1/04-defeat.png),
[defender victory](../artifacts/playable-opponent-encounter-v1/05-victory.png),
and [fresh restart](../artifacts/playable-opponent-encounter-v1/06-restarted.png).
The [native manifest](../artifacts/playable-opponent-encounter-v1/native-results.json)
records exact executable/source hashes, arguments, environment, provenance and
all three exit codes. Their complete authoritative native traces are retained
alongside it. Raw PPM captures and process logs remain in
`target/playable-opponent/native/`. Native wall times include rendering and capture;
use the separate headless measurements above for simulation timing.

## Test and regression results

All required checks passed against the final source:

| Exact command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Exit 0 |
| `rustfmt --edition 2024 --check <31 include! files>` | Exit 0; exact paths in the manifest |
| `cargo check --workspace --all-targets` | Exit 0 |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Exit 0 |
| `cargo test --workspace --all-targets` | 1,301 passed, zero failed, three existing external V3 asset tests ignored |

The two ignored V3 defensive encounter tests were also explicitly enabled and
passed. The unrelated V3 river fixture remains ignored. No map-generation binary
was run. The [verification manifest](../artifacts/playable-opponent-encounter-v1/verification.json)
contains exact argument arrays, exit codes, source hashes and log locations for
every required and focused command.

Focused commands all used `cargo test -p <crate> <filter> -- --nocapture`, except
the V3 filter which also used `--ignored`:

| Crate | Filter | Passed |
| --- | --- | ---: |
| `ech_sim` | `playable` | 15 |
| `ech_app` | `playable` | 5 |
| `ech_sim` | `relocation` | 26 |
| `ech_app` | `relocation` | 9 |
| `ech_sim` | `group_` | 15 |
| `ech_app` | `selection` | 90 |
| `ech_app` | `hierarchy` | 13 |
| `ech_sim` | `membership` | 7 |
| `ech_sim` | `supersession` | 3 |
| `ech_sim` | `command_v13` | 16 |
| `ech_app` | `macro` | 30 |
| `ech_app` | `overview` | 22 |
| `ech_sim` | `defensive_encounter_italy_v3` | 2 |
| `ech_app` | `defensive_encounter` | 4 |
| `ech_app` | `defence_` | 7 |

The complete suite also includes the new player relocation/encounter contract
test: completed player hold survives the active opponent, rejected handoff
leaves state equal, and accepted participant handoff survives relocation
cancellation. Self-contained commander fixtures cover legal contact/capture,
later reinforcement, blocked approaches/backoff, low readiness, retained orders,
invalid admission, objective eligibility/reset/deadline precedence, terminal
rejection and deterministic continuation. App fixtures compare equivalent tick
sequences under different delivery batching and client presentation settings.

`cargo build -p ech_app` and `git diff --check` also passed. Existing native
Italy relocation and normal-source command-input probes were run separately;
their exact invocation, exits and assertion logs are retained in
[native regressions](../artifacts/playable-opponent-encounter-v1/native-regressions.json).
Both exited zero; the latter completed 23 selection/grouping checkpoints including
normal **Create Corps** and **Form Army** controls. Tactical, Formations and Macro
zoom transitions, resize and return transitions retained exact paused simulation
state and stable selection, with zero camera-driven source visits. They use the
existing framework input paths, not manual OS gestures.

Coverage limits: low-readiness fixtures begin with depleted assault units; native
combat-driven depletion-to-regroup was not separately demonstrated. The blocked
fixture uses an impassable wall, not a distinct search-budget exhaustion case.
The explicit hold-reset fixture uses ordinary active combat; other eligibility
losses share the predicate but do not each have a dedicated encounter fixture.
Camera/pause/speed equivalence is tested with application resources and equivalent
tick delivery, not a matched native OS camera-gesture experiment.

## Changed files

| Files | Purpose |
| --- | --- |
| `crates/ech_sim/src/playable_encounter.rs`, `crates/ech_sim/src/playable_encounter/tests.rs` | Authoritative configuration, objective, commander, ownership and deterministic fixtures |
| `crates/ech_sim/src/state.rs` | Encounter tick lifecycle, terminal admission and external supersession notification |
| `crates/ech_sim/src/orders.rs` | Explicit terminal command feedback |
| `crates/ech_sim/src/diagnostics.rs`, `crates/ech_sim/src/lib.rs` | Disposable work counters and exported encounter types |
| `crates/ech_sim/src/scenario.rs` | Reuse the existing standard Division builder within the crate |
| `crates/ech_sim/examples/playable_encounter.rs` | Authoritative V2 comparison and deterministic work evidence |
| `crates/ech_sim/tests/playable_encounter_contract.rs` | Player relocation ownership regression alongside the live commander |
| `crates/ech_app/src/session.rs` | Separate launch/menu session, objective status and fresh restart |
| `crates/ech_app/src/clock.rs`, `crates/ech_app/src/simulation.rs` | Terminal clock/tick batch and explicit command feedback |
| `crates/ech_app/src/main.rs`, `crates/ech_app/src/playable_encounter.rs` | Encounter plugin registration and presentation-only objective marker |
| `crates/ech_app/src/playable_encounter_probe.rs` | Optional real application evidence driver |
| `.gitignore`, `README.md`, `docs/architecture.md`, this document | Tracked evidence directory, normal launch and architecture documentation |
| `artifacts/playable-opponent-encounter-v1/*` | Curated screenshots, traces, results, command/provenance manifests and complete changed-file inventory |

Every changed file is listed individually in
[changed-files.txt](../artifacts/playable-opponent-encounter-v1/changed-files.txt).
No dependencies, map assets, old scenario configurations or existing regression
expectations changed. No commit, reset, merge or push was performed. No unrelated
functional defect was established; the single-pass V3 timing variation is reported
above without claiming an optimisation. Encounter-specific panel overlap, marker
visibility and terminal text scheduling found during visual review were corrected.

## Bounded limits

This is one local rules-based opponent, not a whole-theatre planner. It has three
authored approach candidates, a fixed participant snapshot, a conservative
strong-defence stop and finite lifetime attempts. It can wait out the encounter
instead of finding a globally better attack; a depleted assault is not
automatically replaced by every available rear Battalion. Its last three
Battalions remain uncommitted. Regrouping does not actively withdraw engaged
troops, and exhaustion does not grant automatic reactivation or a new route rule.
There are no combat bonuses, new unit types, new recovery/withdrawal mechanics,
extra HQs, terrain changes, supply, learning or campaign AI.
