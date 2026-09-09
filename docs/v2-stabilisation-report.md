# Offensive Execution V2 stabilisation report

Implemented on 8 September 2026. This is a bounded V2 correction; no V3 systems,
new dependencies, dependency upgrades, staging or commits were introduced.
Existing dirty work was preserved.

## Measured performance findings

The representative fixture has 25 Corps participants, seven separated defender
stacks across two ranks, multiple coordinated combats, territorial advance, and
held/failed contacts. Cautious and Balanced each run for 600 authoritative ticks,
followed by 200 settled ticks. Assertions require territorial change, at least
two combats with multiple attackers, and the expected failed-contact totals.

Baseline stage profiling attributed approximately 57% of Balanced work to
frontline reconciliation and 38% to offensive planning. Overlapping projection
candidates repeatedly calculated the same geometric distances. Planner retry
inputs included combat revisions that advance just from scheduling another
pulse, raw Strength, and unnecessary recovery wakeups. These caused expensive
formation reconsideration even when consumed eligibility and combat power were
unchanged. Candidate construction was already a bounded local greedy procedure;
there was no arbitrary combinatorial Battalion-subset search to replace.

These are measured headless costs, not a complete native frame-time attribution.

| Work over 600 ticks | Cautious before → after | Balanced before → after |
|---|---:|---:|
| Plans checked | 48 → 31 | 239 → 145 |
| Planner revisions | 31 → 24 | 144 → 88 |
| Participant visits | 775 → 600 | 3,600 → 2,200 |
| Fresh local targets | 475 → 111 | 466 → 106 |
| Candidate groups / friendly estimates | 586 → 264 | 567 → 222 |
| Enemy estimates | 5,405 → 649 | 23,930 → 2,113 |
| Exposure evaluations | 1,526 → 792 | 1,090 → 575 |
| Path requests | 492 → 128 | 501 → 141 |
| Dijkstra nodes visited | 2,409 → 589 | 2,400 → 600 |
| Intent writes | 29 → 29 | 67 → 67 |
| Frontline projections | 5 → 5 | 11 → 11 |
| Projection candidate paths | 1,682 → 1,682 | 4,592 → 4,592 |
| Geometric distance evaluations | 1,655,096 → 4,668 | 6,999,928 → 15,806 |
| Combats | 3 → 3 | 7 → 7 |

Distance evaluations exclude comparisons of cached distances: candidate scoring
still computes reverse minima across each path. This is not a claim that all
projection operations fell by the same factor. Observed debug-build workload
times were about 276/1,032 ms before and 193/692 ms in the final separate run for
Cautious/Balanced. Timing is supplementary, subject to machine load and test
scheduling, and is never an automated pass threshold or native FPS claim.

After optimisation, 280/229 route proposals were reused and 209/1,209 active
intents retained. Combat-input changes accounted for 8/54 revisions and readiness
changes for 9/23; these cause counts can overlap. Final settled intervals produce
zero planner revisions, route searches and intent writes. A separate 500-tick
combat-scheduling/nonmaterial-attrition test also produces zero planning.

## Optimisation and decision semantics

- Retry inputs compare exact existing integer combat contributions, posture
  readiness and combat participation/axes instead of raw attrition or scheduling
  revisions. No approximate Strength bucket or alternative combat formula exists.
- Local route proposals reuse retained authoritative decisions only when their
  complete current route dependencies match. Movement rules/profile, terrain,
  local control/occupancy, contact shell, position, orders, membership and
  engagement changes invalidate reuse. Greedy commitment/ranking remains shared
  across the formation; distant lane pathfinding need not repeat for local power
  changes. Four material local changes cause zero distant route searches in the
  25-participant regression.
- Repeated initial group evaluation is avoided until accepted selections change
  availability or commitment. Posture values and group limits remain unchanged.
- Loss of organised readiness and combat engagement transitions notify affected
  origins as well as battle targets. This fixes missed cohesion/estimator changes
  from unassigned neighbours fighting outside a plan's watched area. Notifications
  are focused state transitions, not a new every-pulse origin scan.
- Terminal failed-contact labels and target latches publish in the same decision.
- Projection uses a temporary exact distance table for unique candidate edges;
  all safety gates, candidate paths, symmetric scores and tie-breaking remain.
- An empty pending HQ set returns immediately. Actual reservation construction
  visits indexed active movement orders instead of all retained order history.

The measured workload retains the same intent and combat totals. A 600-tick
oracle compares units, orders, intents, combats, engagement indexes, control,
participant decisions, phase and failed contacts against forced full route
reconsideration. This proves reuse equivalence in the tested workloads; it is not
a saved full-state replay of the pre-stabilisation code. Corrected previously
missed neighbour events can now change a stale decision when the rules require
reconsideration. Earlier failed-contact publication also intentionally corrects
transition timing. Posture tuning and combat rules were not changed.

## Frontline integrity findings

Two presentation defects were reproduced:

1. Independent flat edge heights and offsets left disconnected three-dimensional
   rail joins on raised terrain despite a connected authoritative chain.
2. When control changed after reconciliation during a movement tick, the frontend
   could calculate a new projection under the retained previous generation.
   Render and hit geometry agreed with each other but could disagree with the
   committed effective/deployment generation.

Complete world geometry now shares joins and clears incident terrain before
sector splitting. Rails, caps, teeth and hit tests consume the same cached batch;
failed conversion rejects the complete batch. Presentation reads only current
committed geometry. Pending reconciliation shows selectable authored warning
geometry and suppresses effective sectors, coverage and assignment markers until
the authoritative commit. It does not reconcile from Bevy or alter tick order.

No authoritative chain-loss defect was reproduced. Regressions check legal,
connected, non-repeating chains and render/hit/sector correspondence across six
accumulated capture generations, actual movement-phase pending projection, an
unchanged-geometry commit, invalid conversion, and settled cache reuse. Existing
unresolved semantics and projection validators remain intact. Combat/counter
layer heights were preserved; native screen-space occlusion remains unverified.

## HQ migration and Cautious findings

No HQ migration defect was reproduced. Existing full-front/subordinate-sector
responsibility and hysteresis correctly permit small advances without movement,
then relocate out-of-band HQs after accumulated displacement. An advancing wing's
subordinate HQ can move while Corps/Division HQs remain acceptable near a
stationary wing. Existing tests also cover rearward relocation, friendly-only
routes and the physical HQ echelons. Manual placement remains respected while
acceptable and expires under the established override semantics.

New typed diagnostics expose responsibility geometry/generation, position,
acceptable-band displacement, active/manual destination, last preferred solver
destination, Stay/Move/pending status, manual suppression, no legal versus no
reachable destination, and offensive ownership. Reads do not run solvers. Five
new HQ regressions include a nine-cell migration during an active offensive and
500 settled clone-equivalent ticks with zero HQ work or destination churn.

Cautious's final fixture inactivity is explained by 21 exposure rejections and
four insufficient-strength decisions. Balanced ends with seven latched failed
contacts; 19 participant reasons are FailedContact and four ObjectiveSatisfied.
The selected offensive inspector displays concise retained Hold reasons near
posture/roles, including the actual rejected ratio and threshold. Organisation
text distinguishes a retained rejection from the current policy after a paused
posture command. F3 exposes interval work, render rebuilds and selected-HQ detail,
including refresh after paused commands. Cautious remains 175% odds / 60%
Organisation / 50% commitment / three attackers; Balanced remains 120% / 40% /
75% / four attackers.

## Architecture and instructions

GameState remains pure-Rust authority. Historical decisions/retry inputs remain
authoritative and serializable. Work counters and last-solver observations are
excluded from authority, independent between clones, and never read by planning.
The projection table is ephemeral and exact. Clone-equivalence, cache-clearing,
serialization and combat-index regressions passed; no validators were weakened.

Stable FormationId, capabilities, effective operational membership and fixed
participant snapshots remain the execution boundary. A redundant nominal Corps
guard was removed from HQ responsibility-source lookup; validated participation
drives it. No ad-hoc formation creation or networking was implemented.

AGENTS.md required three durable additions: measure representative work and
compare consumed inputs; publish complete committed frontend generations with
consistent hit geometry; keep diagnostic reads passive and non-authoritative.
Its pre-existing ownership, neighbour-wakeup and included-file formatting
instructions were preserved. It was not used as a milestone changelog.

## Verification

All final required checks passed:

```text
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
git diff --check
cargo run -p ech_mapgen
cargo test -p ech_sim v2_sustained_corps -- --nocapture --test-threads=1
```

Direct included-file formatting also passed with this exact command:

```text
rustfmt --edition 2024 --check crates/ech_sim/src/state/offensive_execution_tests.rs crates/ech_sim/src/state/offensive_planner_tests.rs crates/ech_sim/src/state/offensive_attack_override_tests.rs crates/ech_sim/src/state/offensive_locality_tests.rs crates/ech_sim/src/state/offensive_performance_tests.rs crates/ech_sim/src/state/headquarters_stabilisation_tests.rs crates/ech_app/src/frontline_integrity_tests.rs crates/ech_app/src/toolbar_icon_tests.rs
```

There are **727 passing tests**: 301 app, 39 core, one map-generator integration
test and 386 simulation tests. This milestone adds **24 tests**: nine sustained
planner/invalidation, five HQ, five frontline presentation, two F3 diagnostics,
one inspector explanation, one passive-work-counter and one exact projection
scoring test. Focused runs also passed: 32 V2 tests, 60 frontline-related app
tests, and 15 HQ tests. Initial integration failures (test-only private-field
construction, Clippy's constant-chunk lint, and old speculative-presentation
expectations) were corrected before the final suite; no warning was suppressed.

The application smoke build used a separate output, preserving the previously
open application and avoiding replacement of its executable:

```text
cargo rustc -p ech_app --bin ech_app -- -C debuginfo=0 -C strip=debuginfo -o E:/Project-Echelon/target/ech-v2-stabilisation/ech_app_smoke.exe
```

Build succeeded with the two expected custom-output warnings (adapted output
names and ignored --out-dir). The executable was launched through Start-Process
with WindowStyle Hidden. Its Project Echelon window responded, startup output
was present, stderr was empty, and CloseMainWindow completed normally. Only this
smoke process and its generated executable/PDB/dependency file were cleaned up.
This is startup verification, not native playtesting or render/pointer proof.

Local raw evidence remains under the ignored target/ech-v2-stabilisation
directory: baseline.log, semantic-after.log, final-after.log,
sustained-final.log, workspace-tests.log, and app-smoke-result.json/logs.

## Files changed and preserved

Milestone implementation/documentation:

- AGENTS.md; README.md; assets/rules/README.md.
- docs/architecture.md; docs/prototype-scope.md; docs/v2-stabilisation-report.md.
- crates/ech_app/src/diagnostics.rs; frontline.rs; frontline_integrity_tests.rs;
  main.rs; offensive.rs; operational_ui.rs; toolbar.rs.
- crates/ech_sim/src/diagnostics.rs; frontline.rs; headquarters.rs; lib.rs;
  movement.rs; offensive.rs; state.rs.
- crates/ech_sim/src/state/offensive_execution.rs; offensive_planner.rs;
  offensive_performance_tests.rs; headquarters_stabilisation_tests.rs.

Pre-existing dirty content was retained in shared files. These additional dirty
files belong to earlier work and were preserved:

- crates/ech_app/src/toolbar_icon_tests.rs.
- crates/ech_sim/src/state/offensive_attack_override_tests.rs.
- crates/ech_sim/src/state/offensive_locality_tests.rs.

Nothing was staged or committed.

## Outstanding native checks

- Sustained Corps combat at approximately 25 participants across speed levels,
  with F3 work samples and frame responsiveness recorded. Headless reductions
  do not establish that every source of native lag has been removed.
- Green effective rails and authored pending/unresolved warnings through repeated
  captures, raised terrain, active combat arrows/markers, counters, and zoom/pitch
  changes; verify pointer selection and operational-map readability.
- Visible HQ migration on whole-front advances, asymmetric wings and retreat,
  and manual placements crossing their acceptable bands.
- Inspector clarity and readability for Cautious/Balanced/Aggressive at native
  viewport/UI scales, including Pause/Resume failed-contact reactivation.
