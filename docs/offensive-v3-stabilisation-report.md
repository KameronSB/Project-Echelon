# Offensive Execution V3 stabilisation and operational observability

This is V3 stabilisation, not V4. No new dependency, dependency upgrade, reserve
policy, exploitation depth, formation system, defensive AI or networking was added.

## Reproduced disappearance and limits of the diagnosis

The earliest reproduced fault is in `EffectiveFrontLineCache::result`: a focused
control invalidation makes `committed_effective_front_line_result` return `None`,
because the previous committed record is no longer current. The frontend previously
replaced that complete effective world chain with authored reference geometry.
`update_front_line_rendering` then treated the pending sentinel like unresolved:
it hid ownership/coverage rails, sectors, selection outline and assignment markers,
and displayed the authored warning layer. This is cause **B followed by E** from the
request: the complete committed record still exists in simulation history, but the
frontend replaces its presentation. It is not an authoritative chain-loss finding
or a mesh-despawn finding; retained layer entities are hidden.

The movement phase can capture after that tick's reconciliation stage. Pausing
there stops the next reconciliation, leaving the visual downgrade indefinitely.
Gameplay command handling also remains enabled while paused. No new tick is needed
for the frontend to consume an already-pending revision. The newly added
`paused_pending_frontline_retains_committed_visible_generation` failed before the
fix at the first frontend update, with ?pending projection erased the committed
rail while paused?. The old movement-capture regression explicitly required that
loss of effective presentation; it has been replaced with continuity assertions.

**A periodically disappearing/reappearing line under completely unchanged paused
state was not reproduced.** The proven pending transition explains loss and
persistence while paused, but is not proof that every native flicker report has
this cause. Camera/zoom/pitch occlusion, sustained GPU presentation and native
pointer behavior still need playtesting. The new visibility observations separate
enabled layers from layers visible in camera views for that investigation.

## Correction and generation semantics

| State | Presentation | Operational authority |
| --- | --- | --- |
| Complete resolved commit | Complete converted effective generation | Current resolved queries remain available |
| Replacement pending | Retain previous complete effective rails, caps, teeth, sectors, outline and cached markers | Current-result query returns None; no new decisions from historical geometry |
| Complete replacement | Convert all shared joins, then replace presented generation | Normal current authority |
| Committed unresolved | Full authored warning chain; effective markers cleared | Existing unresolved blocking and warning reasons |
| Failed resolved conversion | Retain previous complete same-source presentation; record failure | Simulation authority stays independent |
| Explicit source edit/deletion | Previous source snapshot invalidated | Existing command/reconciliation semantics |

`last_committed_front_line_presentation` reads the last committed record and its
projection/effective generations, not a speculative projection or continuation
seed. The stricter current-result getter is unchanged. A cold cache can recover
historical rails/sectors during pending reconciliation without running projection;
assignment markers first observed while pending remain absent until a resolved
commit supplies them. Warm caches retain their complete marker batches.

The frontend has separate observed-current and presented stamps/results. Rendering
and hit testing consume the same cached world-edge batch. Sector splitting uses
those shared joins; selection remains tied to stable FrontLineOrderId. Pending
polling does not replace that batch or reconvert it. Conversion rejection retains
the previous whole batch and only retries after relevant authoritative invalidation.
Committed unresolved results are never disguised as current resolved frontage.

Mesh and visibility publication now precede asset events, bounds calculation and
visibility propagation. This removes ambiguous ordering at the mesh/visibility
boundary; it is not claimed as a separately reproduced native root cause. F3 adds
retained-pending counts, conversion failures, enabled layers and camera-visible
layers. Debug logging records visibility-count transitions. No periodic rebuild
or presentation-driven authoritative reconciliation was introduced.

Generation proof includes the existing six-generation capture regression comparing
exact mesh vertices, shared joins, sectors and hit segments; the real movement-phase
pending/commit test; unchanged-effective-generation commit; committed unresolved
cleanup; forced conversion failure; cold pending reconstruction; and paused camera,
hover, F3 and role-filter activity retaining generation/hit identity. The paused
regression first runs 32 unchanged resolved frames, then 64 pending frames, with
unchanged geometry/mesh/marker counters after settlement and unchanged GameState/work.

## Role controls and native observation

The selected offensive toolbar has three rows within 424 by 192 authored pixels,
using the existing responsive hit-test and named-tooltip system:

- Highlight All participants, Hold, Attack, Support, Reserve waiting and
  Committed/Exploiting. Clicking the active filter again disables it.
- Select Reserve Cohort and Select Uncommitted Reserves.
- Next operational detail, cycling summary, Hold reasons, every retained breach,
  and every retained commitment before returning to the summary.

Selected-plan badges show H/A/S/R/E with named tooltips beside unit counters.
Committed/Exploiting state takes E precedence; other badges read the retained local
role. Stacked participants get separate badge positions. Badges use a small local
UI rectangle, not opaque map-cell overlays or recoloring the frontline. Unchanged
badge entities are reused. Closing/changing the plan clears its overlay; removed,
missing or off-map participants are excluded from rendering/selection.

**Select Reserve Cohort** replaces the normal local unit selection with sorted,
deduplicated, existing on-map, nonremoved participants in the selected plan's
current `reserves.selected` set. This includes committed/exploiting and retained
halted reserves. Released/manual members no longer in that authoritative set are
not added back. **Select Uncommitted Reserves** further requires the waiting Reserve
role and excludes active commitments. Selection uses the existing generic
`MapSelection::select_units` primitive and keeps the plan inspector open. Highlight
never changes that selection. Neither action queues GameCommands, issues orders,
changes reserve assignment, mutates membership or creates a formation.

The summary shows participant and Hold/Attack/Support counts, policy, cohort/target,
waiting reserves, committed/exploiting reserves, candidate/secured breaches, active
exploitation, failed contacts and manual overrides. Local-role counts and reserve
cohort/commitment counts describe distinct dimensions and need not sum together.
Detail pages show captor/responsibility IDs, captured location, security reason,
shoulders/support, observed reserve availability, eligible/attempted reserve counts,
admission reason, committed UnitIds, pinned depth, participant state, last local
decision and halt reason. Paging prevents these records being buried below summary
text in the compact inspector; native text readability remains a manual check.

`OffensiveCommitmentObservation` is a typed retained observation written during
existing reserve admission, with NotEvaluated, ExploitationDisabled,
BreachNotSecured, PerBreachLimit, NoEligibleReserve, NoFriendlyApproach and Committed
reasons. Availability is read from the last consumed security input. These are the
last pass's observations, not a cumulative event log or a promise to move. Existing
participant decision/commitment state also exposes an overall commitment-ceiling
hold, legal-approach stall or safety/depth halt. No frontend reimplements security,
reserve ranking, pathfinding or combat estimates.

## Controlled V3 acceptance

The existing open-front scenario now explicitly selects Balanced / 20% / Limited.
It runs 25 participants for 1,200 active ticks and 200 settled ticks using real
commands, movement and combat. No direct test coordinate-entry or combat-resolution
call manufactures its victories. The previous Auto/Balanced policy is numerically
equivalent; production policy values were not changed.

- Initial target/cohort: exactly 5/5; UnitIds 50101, 50102, 62003, 62007 and 62013.
- Waiting reserves remain unengaged, on friendly local frontage territory, inside
  the existing three-cell availability rule, without routine assault intents.
  They are not forced onto the contact line.
- Eight combats, up to five simultaneous, with multiple coordinated attacks.
- Six actual combat breaches become secured; capture-before-security and successful
  admission observations are asserted. The initial unsafe-candidate/widening cases
  remain covered separately by the existing security tests.
- Four reserve commitments, retaining participant/responsibility identity.
- 50101 and 50102 exploit breach 14 to maximum depth 2/2 and halt with DepthLimit.
- 62013 halts at depth zero with NoLegalApproach; 62007 retains Exploiting at depth
  zero with no legal progress and settles. A commitment is not a guarantee of an
  immediately open route through crowded friendly cells.
- Eight failed contacts remain latched throughout; no unrelated breach retries them.
- Combat indexes validate on every tick. All 1,400 ticks remain equal to a clone
  whose disposable sector caches/counters are independently cleared.

The focused V3 suite also verifies loss of connection/unsafe exploitation,
manual Shift queues, membership removal, low readiness, pause/resume/cancel,
completion, reserve stability under small readiness changes, support withdrawal,
partial shared-combat cleanup and pinned depth after reactivation. No reserve
selection redesign, percentage tuning or ownership-rule change was necessary.

## Deterministic performance evidence

The open-front workload was run before implementation and after observer changes.
Every measured work field matched. Selected figures:

| Work over 1,200 active ticks | Before | After |
| --- | ---: | ---: |
| Plans / planner revisions / participant visits | 223 / 133 / 2,919 | 223 / 133 / 2,919 |
| Local targets / candidate groups | 116 / 276 | 116 / 276 |
| Ordinary / exploitation path requests | 145 / 19 | 145 / 19 |
| Intent writes | 79 | 79 |
| Reserve selections / role writes | 49 / 5 | 49 / 5 |
| Breach evaluations / revisions | 355 / 86 | 355 / 86 |
| Connection searches / visited nodes | 948 / 3,865 | 948 / 3,865 |
| Exploitation reconsiderations / commitments | 118 / 4 | 118 / 4 |
| Movement searches / visited nodes | 164 / 915 | 164 / 915 |
| Frontline projections / geometric comparisons | 22 / 106,355 | 22 / 106,355 |
| HQ solves / routes | 4 / 1 | 4 / 1 |

The final 200 ticks produce zero in **every** measured simulation work counter.
The retained V2 Cautious/Balanced measurement also reproduced 24/88 planner
revisions, 128/141 paths, 29/67 intent writes and 4,668/15,806 geometric comparisons,
with zero V3 work. Measurements use exact counts, not machine-specific timing limits.

Unchanged selected-plan frames perform no role-set reconstruction. A one-participant
role change increments the changed-entry count by exactly one. Filters reuse that
set; screen projection visits only highlighted participants, never all world units.
The badge test reuses identical entities for 100 frames, verifies a named tooltip
at UI scale 2, and cleans up on close without changing simulation work. A separate
120-frame inspector/filter test sends no commands, preserves GameState, and then
matches the unobserved clone through 100 future ticks. Paused presentation performs
zero authoritative projection/planner/reserve/breach/exploitation/HQ work. Normal
rendering and screen projection still happen; these are not native FPS measurements.

## Multiplayer and future ad-hoc boundary

All existing decisions, IDs, reserve history, breach provenance, envelopes and depth
remain pure Rust authority. The new typed observations support serde and equality,
but no planner consumes them or uses them as retry authority. No Bevy identity,
local filter, badge, tooltip, inspection page or selection enters GameState.
A future capable ad-hoc FormationId can reuse the same participant-role view;
future formation creation must submit an explicit stable-UnitId command. No
administrative parent changes or ad-hoc creation/dissolution is implemented.

## Verification and environment

Final workspace total: **781 passing tests**, none ignored: 320 app, 43 core,
417 simulation and one map-generator CLI test. Ten tests were added (eight app,
two simulation); existing generation and sustained-lifecycle regressions were
strengthened or corrected for the new pending semantics.

Commands executed successfully on the final code unless otherwise noted:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <all 15 literal include! files>` | Passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 781 passed |
| `cargo test -p ech_app --bin ech_app frontline::tests` | 50 passed |
| `cargo test -p ech_app --bin ech_app offensive::` | 15 passed |
| `cargo test -p ech_app --bin ech_app role_buttons` | 1 passed |
| `cargo test -p ech_sim v3_` | 30 passed |
| `cargo test -p ech_sim shared` | 6 passed |
| `cargo test -p ech_sim settle` | 9 passed |
| `cargo test -p ech_sim v3_sustained_open_corps_front -- --nocapture` | Passed; before/after measurements |
| `cargo test -p ech_sim v2_sustained_corps_workload_measurement -- --nocapture` | Passed; both postures |
| `cargo run -p ech_mapgen` | Expected GIS-placeholder output |
| `cargo run -p ech_app` | Build/startup smoke; responding Project Echelon window |
| `git diff --check` | Passed |
| `git diff --cached --name-only` | Empty; nothing staged |

The deliberate pre-fix paused regression failed as expected. Intermediate test
runs caught old pending-hide expectations and a primary-selection assertion that
assumed the first ID; ordinary selection deterministically chooses its existing
primary convention. Clippy caught an oversized system parameter list, corrected
with grouped viewport inputs. These failures are not claimed as passing runs.

A normal-target rebuild failed with disk-full error 112 on E:. No existing build
artifacts were deleted. Subsequent verification used a fresh writable temporary
Cargo target on C: and these process-local environment values:

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'ech-v3-stabilisation-target'
$env:CARGO_PROFILE_DEV_DEBUG = '0'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_INCREMENTAL = '0'
```

Dependency versions, Cargo manifests and repository build settings were unchanged.
The pre-existing `ech_app/build.rs` linker workaround was preserved verbatim.
Formatting was applied only to intentionally edited Rust files; direct includes
were checked separately with this exact PowerShell invocation:

```powershell
$taskIncludedFiles = @(rg --files crates -g '*.rs' | ForEach-Object {
    $taskSource = $_
    Select-String -LiteralPath $taskSource -Pattern 'include!\("([^"]+)"\)' -AllMatches |
        ForEach-Object {
            foreach ($taskMatch in $_.Matches) {
                Join-Path (Split-Path $taskSource) $taskMatch.Groups[1].Value
            }
        }
})
rustfmt --edition 2024 --check $taskIncludedFiles
```
 Logs are in `%TEMP%/ech-v3-stabilisation-*.log`, baseline
status/diff/source copies in `%TEMP%/ech-v3-stabilisation-baseline`.

Native launch used `Start-Process -WindowStyle Hidden` with repository working
directory and separate logs. Both smoke instances reached a responding Project
Echelon window and were closed by matching this task's temporary executable path;
CloseMainWindow succeeded and the actual application processes exited within ten
seconds. An early close request during startup did not exit within ten seconds;
it was repeated once the actual titled window was ready. The startup smoke preceded the final text-only shortening of inspector labels;
rendering and scheduling code were the same. No usable executable
exit-code value was returned by the process API, so none is claimed. No panic was
logged. An existing application under `E:/Project-Echelon/target/debug` was left
untouched. Startup/close does not prove visual flicker, pointer, readability or FPS.

## AGENTS.md and working-tree safety

AGENTS.md now requires complete committed presentation retention while pending/
paused, separate operational authority, and publication before visibility. It also
requires role highlighting/stable-ID selection to stay client-local, with later
membership-changing actions crossing GameCommand. These are durable engineering
rules, not a milestone changelog.

Initial status: **23 modified tracked files and 12 untracked files (35 total)**.
The initial diff stat was 23 files, 1,372 insertions and 66 deletions. The user-owned
baseline was copied before implementation. No reset, checkout/revert, clean, stash,
stage, commit, dependency upgrade or unrelated automated refactor was run.

Initial `git status --short`:

```text
 M AGENTS.md
 M README.md
 M assets/rules/README.md
 M crates/ech_app/src/diagnostics.rs
 M crates/ech_app/src/frontline.rs
 M crates/ech_app/src/offensive.rs
 M crates/ech_app/src/operational_ui.rs
 M crates/ech_app/src/toolbar.rs
 M crates/ech_app/src/toolbar_icon_tests.rs
 M crates/ech_app/src/toolbar_icons.rs
 M crates/ech_core/src/lib.rs
 M crates/ech_sim/src/diagnostics.rs
 M crates/ech_sim/src/lib.rs
 M crates/ech_sim/src/offensive.rs
 M crates/ech_sim/src/orders.rs
 M crates/ech_sim/src/state.rs
 M crates/ech_sim/src/state/offensive_execution.rs
 M crates/ech_sim/src/state/offensive_execution_tests.rs
 M crates/ech_sim/src/state/offensive_performance_tests.rs
 M crates/ech_sim/src/state/offensive_planner.rs
 M crates/ech_sim/src/state/offensive_planner_tests.rs
 M docs/architecture.md
 M docs/prototype-scope.md
?? crates/ech_app/build.rs
?? crates/ech_app/src/frontline_authoring_tests.rs
?? crates/ech_app/src/offensive_authoring_tests.rs
?? crates/ech_core/src/line_authoring.rs
?? crates/ech_sim/src/breakthrough.rs
?? crates/ech_sim/src/offensive_reserves.rs
?? crates/ech_sim/src/state/offensive_breakthrough.rs
?? crates/ech_sim/src/state/offensive_breakthrough_tests.rs
?? crates/ech_sim/src/state/offensive_reserve_tests.rs
?? crates/ech_sim/src/state/offensive_reserves.rs
?? crates/ech_sim/src/state/offensive_v3_sustained_tests.rs
?? docs/offensive-v3-report.md
```

This milestone intentionally changed these **22 files** (including four new files):

- `AGENTS.md`
- `README.md`
- `assets/rules/README.md`
- `crates/ech_app/src/diagnostics.rs`
- `crates/ech_app/src/frontline.rs`
- `crates/ech_app/src/frontline_integrity_tests.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/operational_ui.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_app/src/toolbar_icon_tests.rs`
- `crates/ech_app/src/toolbar_icons.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/state.rs`
- `docs/architecture.md`
- `docs/prototype-scope.md`
- `crates/ech_app/src/offensive_observability_tests.rs`
- `crates/ech_app/src/offensive_roles.rs`
- `crates/ech_sim/src/breakthrough.rs`
- `crates/ech_sim/src/state/offensive_breakthrough.rs`
- `crates/ech_sim/src/state/offensive_observation_tests.rs`
- `crates/ech_sim/src/state/offensive_v3_sustained_tests.rs`
- `docs/offensive-v3-stabilisation-report.md`


Eighteen pre-existing dirty files remain byte-for-byte unchanged after normalising
line endings: core lib/line_authoring; sim diagnostics, offensive, orders,
execution/execution_tests, performance_tests, planner/planner_tests,
reserve definitions/planner/tests, breakthrough_tests; app build.rs and both
previous authoring-test files; and the original V3 report. Shared-file edits preserve
unrelated existing hunks, including provisional authoring, policy controls,
inspector layout and diagnostic work. The only new edits to operational_ui.rs are
two geometry-recomputation expectations. The original V2/V3 reports remain historical;
this report supersedes their pending-presentation behavior.

Final status: **24 modified tracked files and 16 untracked files (40 total)**;
nothing staged or committed. Exact status follows below.

## Outstanding native checks

Playtest repeated active advances followed by a long pause; pan/zoom/pitch and toggle
F3, hover, line/plan selection and each role filter. Confirm rails remain readable
beside counters, combat borders/arrows, objectives and stacked role badges. Verify
pointer hits, tooltip/inspector readability at supported scales, and sustained frame
responsiveness. In particular, reproduce any periodic loss under *unchanged* paused
authority and inspect enabled/camera-visible counts. That specific native case remains
unverified; this report does not equate startup or headless continuity with its proof.

## Final git status

```text
 M AGENTS.md
 M README.md
 M assets/rules/README.md
 M crates/ech_app/src/diagnostics.rs
 M crates/ech_app/src/frontline.rs
 M crates/ech_app/src/frontline_integrity_tests.rs
 M crates/ech_app/src/offensive.rs
 M crates/ech_app/src/operational_ui.rs
 M crates/ech_app/src/toolbar.rs
 M crates/ech_app/src/toolbar_icon_tests.rs
 M crates/ech_app/src/toolbar_icons.rs
 M crates/ech_core/src/lib.rs
 M crates/ech_sim/src/diagnostics.rs
 M crates/ech_sim/src/lib.rs
 M crates/ech_sim/src/offensive.rs
 M crates/ech_sim/src/orders.rs
 M crates/ech_sim/src/state.rs
 M crates/ech_sim/src/state/offensive_execution.rs
 M crates/ech_sim/src/state/offensive_execution_tests.rs
 M crates/ech_sim/src/state/offensive_performance_tests.rs
 M crates/ech_sim/src/state/offensive_planner.rs
 M crates/ech_sim/src/state/offensive_planner_tests.rs
 M docs/architecture.md
 M docs/prototype-scope.md
?? crates/ech_app/build.rs
?? crates/ech_app/src/frontline_authoring_tests.rs
?? crates/ech_app/src/offensive_authoring_tests.rs
?? crates/ech_app/src/offensive_observability_tests.rs
?? crates/ech_app/src/offensive_roles.rs
?? crates/ech_core/src/line_authoring.rs
?? crates/ech_sim/src/breakthrough.rs
?? crates/ech_sim/src/offensive_reserves.rs
?? crates/ech_sim/src/state/offensive_breakthrough.rs
?? crates/ech_sim/src/state/offensive_breakthrough_tests.rs
?? crates/ech_sim/src/state/offensive_observation_tests.rs
?? crates/ech_sim/src/state/offensive_reserve_tests.rs
?? crates/ech_sim/src/state/offensive_reserves.rs
?? crates/ech_sim/src/state/offensive_v3_sustained_tests.rs
?? docs/offensive-v3-report.md
?? docs/offensive-v3-stabilisation-report.md
```
