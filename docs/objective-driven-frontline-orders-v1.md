# Objective-driven Frontline Orders v1

Project Echelon attaches one optional geographical point objective to an existing
frontline operation. Ordinary frontline orders without this intent keep their
existing defensive and offensive behaviour. The accepted playable opponent
encounter retains its separate objective, timer, commander and restart rules.

## Normal play

```powershell
cargo run -p ech_app -- --scenario=italy-objectives
```

The separate demonstration uses the unchanged checked-in Northern Italy V2 map,
with the player commanding Side A. It starts paused with a real Infantry Division
and its existing frontline selected. The opposing independent Regiment receives
a Hold objective through the same faction-authorised command boundary. It does
not run the playable encounter's commander on that roster.

1. Select the Division and its frontline, then **Add objective**.
2. Click the loaded microhex `(-2,-5)`, inspect the exact highlighted target, and
   choose **Hold**. The default is **Holders: 1**, **Secure: 0 min**.
3. Press **Confirm objective**, read accepted/rejected feedback, then **Resume**.
   Inspect physical arrival and the held state. Incoming routes are not holders.
4. Pause and **Edit objective**. Choose **Capture and Hold**, click `(1,-3)`,
   review and confirm, then resume ordinary travel and combat. Inspect the
   transition into continued holding after capture.
5. **Cancel draft** or Escape discards unconfirmed intent. **Cancel objective**
   releases only its owned work. **Restart encounter** reloads the demonstration.

When replacing relocation or an existing offensive task, review the named current
owners and choose **Allow handoff** before confirmation. Consent applies to that
proposal only. Rejection or draft cancellation never releases existing holds.
Later accepted manual unit orders permanently release those participants from
the objective snapshot. Cancelling the objective cannot erase those newer orders.
Legacy **Offensive Line** creation and unrelated Execute/Resume commands also
require an explicit objective edit or cancellation while a point task owns the
scope. An Army command cannot bypass a delegated child's retained point duty.
Linked Capture controls and an already admitted defensive counterattack policy
retain their existing execution paths.

V2 has stable loaded cell identifiers but no stable named-place feature records.
Its objective labels therefore use exact coordinates and the loaded cell ID.
Where a session loads the existing named-place records, presentation resolves the
record associated with the selected cell. Labels never replace the authoritative
microhex target. No city identity, supply hub or logistical benefit is invented.

## Authoritative contract

The stable linked `FrontLineOrderId` identifies the operation. A retained objective
record stores its authoring revision, faction, owning formation, executing source
and formation, exact target, task, policy version, participant snapshot, permanent
releases, owned holder duties, progress and blocked reasons. These records use
serde and participate in deterministic `GameState` continuation. There is no new
save-file format or networking framework.

`preview_frontline_objective` is passive: it validates structure and captures
source/participation revisions, effective membership, current order revisions and
explicit handoffs without routing or reserving units. `SetFrontLineObjective`
re-derives that proposal and commits the complete operation/ownership transaction
only if it still matches. `ClearFrontLineObjective` checks the authoring revision.
Player and AI use these same commands through `apply_faction_command`.

The first version accepts one traversable loaded microhex within four cells of a
resolved primary responsibility. It does not enlarge a frontline or acquire a
neighbour's scope. Unresolved or unsupported topology fails closed. Hold admission
requires friendly control; hostile targets require Capture and Hold. Admission is
not proof that later routes, readiness, capacity or combat will succeed.

Corps retain the existing source-owned executor and effective subordinate
responsibilities. Army intent must resolve to one actual delegated Corps source;
ambiguous point scope requires selecting the responsible Corps. The Army never
receives a Battalion execution roster. Container-only formations and unsupported
scope are rejected. No new command hierarchy is created.

Later attachments do not join the participant snapshot. Leaving effective
membership/source responsibility or receiving a newer admitted manual task
releases the affected participant. Authored edits require a fresh proposal;
effective frontline reprojection never rewrites the geographical target. Source
invalidation suspends the objective and releases its owned movement, preserving
inspectable intent and the fixed target.

## Hold and capture semantics

The default requirement is one physically present eligible combat Battalion; the
explicit configurable range is one through four. Only authorised retained
participants count toward this operation's requirement. HQs, labels, counters,
incoming routes, routed/defeated units and units without Organisation do not count.
The shared objective observation uses existing territorial control, occupancy,
combat-target and combat-unit eligibility predicates. Opposing occupancy or an
active combat targeting the cell prevents an uncontested hold.

The explicit securing interval defaults to zero. It is not the playable encounter's
four-hour victory interval. Eligibility starts an interval at zero; uninterrupted
subsequent tick intervals accumulate progress. Loss or contest resets progress.
Normal progress is evaluated after movement, combat and recovery. Securing also
requires a currently resolved, legal linked responsibility and an active defensive
executor. A capture that invalidates the current projection immediately retains
Hold ownership, but reports **Source unresolved** until the next ordinary
reconciliation commits the responsibility. That pending interval does not count
toward securing. A secured objective changes operational status and continues
holding; it never freezes simulation time or changes scenario victory configuration.

Defensive allocation first preserves mandatory frontage. Objective reinforcement
then uses available authorised participants, the existing physical donor and
combat-power coverage checks, and ordinary friendly-only defensive routing.
Physical occupancy and projected combat-power coverage remain separate facts.
A force unable to supply both frontage and the objective reports a shortfall.
No unit is created, counted in two different holder duties or teleported.

Retained holder assignments protect actual arrival and in-progress owned movement
from optional reserve staging and responses. The allocator retains equivalent
orders, checks at an eight-tick cadence, evaluates at most four ranked candidates
per decision and admits at most three new duties. Ranking reads the finite admitted
participant snapshot; the four-candidate cap does not make that ranking or a
frontage donor check constant-cost. Failed local route attempts back off
for 24 ticks and stop after three failures per unit until an explicit fresh edit.
Routes use the existing defensive horizon and movement solver; these are candidate
and query-count bounds, not a claim of a new per-query node limit. Ordinary capacity
blocking retains the movement engine's existing retry rules.

Capture and Hold uses an opt-in point target in the existing offensive plan and
executor. Existing readiness, reserve, donor safety, contact, combat, capacity and
route rules apply. Required physical frontline holders remain in place; attack
groups use a stable jointly safe subset of the remaining authorised participants.
Point operations wake the existing planner every eight simulation ticks as well
as on its existing focused input changes. Equal consumed inputs retain decisions
and routes. This is a finite admitted-roster bound, not a constant three-command
cap on the offensive executor: its existing Balanced posture permits up to four
attackers in a local group and a 75% commitment envelope. Route-query counts and
visited nodes are measured separately below.

Capture transitions monotonically into retained Hold authority,
stopping further operation-owned offensive commitment. Later loss does not silently
restart the capture phase. Hold itself grants no unrestricted counterattack or
withdrawal permission; existing explicitly admitted defensive policies still apply.
Invalid resolved source responsibility pauses Capture through the existing
offensive cleanup contract. Recovered geometry does not silently restart it; a
fresh objective command or explicit existing offensive execution control is
required. Routine pending projection is reconciled before this lifecycle check.

The observation boundary remains the current sandbox's exact faction-aware
estimator and indexed local occupancy. Objective inspection performs no route or
projection work, introduces no fog-of-war model and displays only the player's
admitted objective intent. The opponent's point assignment is not player map
intelligence.

## Preservation and evidence boundary

The original implementation preserved 39 uncommitted encounter files and its
then-current local traces. That ignored storage is absent from the resumed
environment and cannot serve as current verification evidence. The retained
accepted encounter artifacts and the established V3 CSVs remain available.

The 11 October resumption inspected `E:\\Project-Echelon`, branch `main`, starting
HEAD `e66eec4fe3de3be3e351d6d378c29b280e616849`, all accumulated source and
artifact changes, and the configured `origin`/`main` upstream. It preserved all
67 changed/new files, the current index, and staged/unstaged binary patches under
ignored `target/objective-frontline/resume-backup-20261011/` before source edits.
No interrupted Cargo, Rustc or application process was live. Final verification
and native evidence are freshly executed against the delivered source.

The normal demonstration has no capture environment requirements. Optional native
evidence uses framework pointer events through production controls, not manual OS
gestures. Evidence drivers must never inject positions, territorial control,
Strength, Organisation or combat outcomes.

## Remaining scope limits

- One point and one resolved primary component per operation; the target must be
  within four microhexes of the existing responsibility.
- Corps use current capability-based execution. Army targets must resolve to one
  existing delegated Corps; ambiguous scope requires selecting that Corps.
- Capture uses the existing narrow approach lanes, reserve/readiness rules and
  failed-contact latch. It does not add a flank or theatre planner.
- Lost Hold targets wait for friendly access or the existing explicit defensive
  policies. A fresh Capture and Hold edit is needed to authorise a new offensive
  task; Capture never restarts merely because a secured target was lost.
- Exhausted Hold route attempts need an explicit fresh edit. Per-query search cost
  remains that of the existing movement solver and is reported as visited nodes.
- V2 point labels are coordinates and stable loaded cell IDs. It has no stable
  named-place catalog, functional supply targets or logistics effects.
- Continuation tests cover retained authoritative records and the existing clone
  boundary, not a new user-facing save/load workflow.

## Final authoritative verification — 11 October 2026

The delivered Rust source passed formatting, direct formatting of all 33 `include!`
files, workspace check, strict all-feature Clippy, the full workspace test suite
(`1343 passed`, `0 failed`, `3 ignored`), application/example builds and all focused
objective, ownership, relocation, supersession, membership, selection, hierarchy,
OOB, zoom and encounter filters. The two opt-in V3 map tests also passed. Exact
commands, exit codes and timings are in
[verification.json](../artifacts/objective-frontline-orders-v1/verification.json).
Source hashes were checked after every command and before the isolated evidence
runs; the release review checks the corresponding canonical staged Git blobs.

The comparable 600-tick runs demonstrate an allocation change, not just a marker.
Without a Side A objective, Battalion 1004 finishes at `(-3,-4)` and the proposed
target `(-2,-5)` has no eligible holders. With Hold assigned, the same Battalion
travels normally to `(-2,-5)`, secures it at tick 6 and remains there at tick 600.
This is the sole final-position difference. Mandatory frontline holders 1001,
1002 and 1003 remain physically present at their three required positions.

Capture and Hold reaches ordinary contact at tick 33 and uncontested physical
capture at tick 97. Hold ownership is retained immediately; the pending source
projection reports `SourceUnresolved` until ordinary reconciliation permits
`Secured` at tick 98. Battalion 1006 still physically holds `(1,-3)` at tick 600,
with 502 ticks of securing progress and zero further offensive intent writes
after the Holding transition. Each case repeats all 601 observations, work deltas
and its complete final authoritative state exactly. Restart restores the complete
initial authoritative state.

In the same debug profile and isolated sequential run, median/p95 tick times in
microseconds were no-objective `53/1323`, Hold `80/3756`, Capture `108/5250`.
Their movement-search/node totals were respectively `1/309`, `1/39`, `54/1769`.
Capture's busiest observed tick used ten searches and 1150 visited nodes. These
are comparable observations, not performance guarantees or optimisation claims.
Full deterministic counters and command provenance are in the
[evidence report](../artifacts/objective-frontline-orders-v1/README.md).

All 1803 non-timing CSV rows from the adequate, gap and overextended V3 regression
runs match the established baseline. Final physical coverage remains `4/4`,
`4/4`, and `3/8` with five empty positions. The accepted playable encounter's
retained decision, command, work and outcome fields match; its baseline,
reinforced and fortified outcomes remain ticks 84, 81 and 384. Ordinary player
reinforcement still changes the later observed defence and triggers reserve
commitment. The original full headless encounter rows are absent in this resumed
environment, so the report explicitly distinguishes retained-field comparison
from fresh full-trace repeatability. Accepted baselines were not rewritten.

The native demonstration uses production controls with framework pointer and
`ButtonInput` events, not manual OS gestures. Its sequence first assigns Hold,
then edits to Capture and Hold: real capture occurs at tick 99 and Secured at
tick 100, followed by 20 continuously held ticks. This input sequence differs
from the direct Capture-only comparison above. View-only camera poses produce
actual Auto diameters of 24, 64 and 112 logical pixels, asserting Macro,
Formations and Tactical representation, a visible fixed-target marker and exact
paused `GameState` equality at each level.

The same native run selects physical Battalion 1005 through the ordinary counter
access flow and admits a normal **Move** command. The objective permanently
releases it; after selecting the actual Division's OOB row and using
**Front Line**, **Add objective**, **Cancel objective**, the exact newer manual
order remains unchanged. **Restart encounter** restores full initial `GameState`,
paused clock, empty pending command queue and reset objective-authoring state.
Successful screenshots, exact commands and assertions are curated in the
[evidence directory](../artifacts/objective-frontline-orders-v1/README.md).
Failed attempts and raw renderer captures remain locally under ignored `target`.

All six final native launches exited successfully: the objective demonstration,
Italy relocation, normal-source command input/hierarchy (23 checkpoints), and
the baseline, reinforced and fortified playable encounters. Source and executable
hashes remained unchanged before and after every launch. The input and relocation
runs preserve the accepted production scenario rather than injecting substitute
forces. The three earlier failed objective attempts are recorded as failures;
the final successful screenshots are the release proof. The last failed physical
HQ helper relied on optional micro-counter diagnostics that were not enabled,
not a failure of the HQ controls. The independent normal input regression covers
those controls, and the objective sequence uses the actual visible OOB row.

No unrelated source regression was found. The original full historical headless
playable traces remain unavailable as described above. Recovery copies and raw
evidence are preserved locally outside the commit. The full cumulative release
file list is in
[changed-files.txt](../artifacts/objective-frontline-orders-v1/changed-files.txt).
