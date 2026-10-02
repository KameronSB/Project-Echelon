# Operational Cohesion V1.2 - Project Echelon

## Inspection findings

No screenshot, replay or saved playtest state accompanied this milestone. The
specific reported holes cannot be classified retrospectively. The code audit
found both legitimate visual spacing and mechanisms that could hide a real
coverage deficit.

Previously, `FrontLineCoverage` divided organised roster count by distinct
friendly frontage cells. It also counted physical alignment, but neither value
proved local coverage. Deployment assigns a target cell and stack slot within
current component/sector responsibility. Several contact edges can share a cell.
V1 defensive assessment summed nearby faction power within one hex, including
reserves, independently for each observation. It only classified absent power as
a coverage threat when an enemy was also observed. Donor safety checked the
donor's radius-two neighbourhood instead of every window that donor supported.
Valid old assignments were intentionally preserved, so geometric spacing alone
did not trigger redistribution.

Death, combat completion, order completion and offensive release already had
local notifications. Missing shared release arbitration, stale retained duties,
and completed player plans continuing to reserve their source could nevertheless
prevent available units from returning to defensive needs. These are assignment
and lifecycle problems. This milestone does not repair them by changing topology.

## Coverage and reserves

`frontage_coverage_observation(source)` is a passive query of committed topology,
responsibility, deployment, readiness and movement provenance. It returns no
usable windows while current projection is pending/unresolved. It performs no
projection, route search, scheduling or diagnostic-counter mutation.

One window corresponds to a distinct friendly contact cell on a component;
multiple physical edges at that cell do not multiply its load. Version 1 of
`FrontageCoverageRules` permits one battalion to support at most three windows
within one hex of its assigned position and current responsibility. Its actual
Strength-scaled defensive combat value is divided between those windows using
stable integer remainders, never copied in full into each window. The provisional
minimum is three defensive-power units per window. A full-strength prototype
infantry battalion has ten defensive power, so this permits a multi-cell span.
This is an operational coverage rule, not a new ranged combat or combat-loss rule.

Each window reports required, assigned, physically present and incoming power.
Incoming power needs a current waiting/moving automatic route to the assigned target
whose remaining cells are friendly, traversable and free of hostile occupants.
It does not count as physically present. Manual queues and reserves do not count
as committed line coverage. Moving offensive participants are unavailable.
Established fallback positions replace forward contact cells for this observation.

| Condition | Meaning |
| --- | --- |
| Covered | Present assigned power meets the minimum load |
| Thin | Some present power, or sufficient committed incoming power, but not yet enough present power |
| Gap | No adequate present or incoming coverage and no adjacent observed enemy |
| CriticalGap | The same absence with an adjacent observed enemy |

The existing defensive pressure estimator remains responsible for stronger enemy
concentrations; Covered means minimum coverage, not guaranteed victory.

Repair checks local candidates in stable priority order: a suitable unit already
assigned to the target, same-component reserve, safe local surplus, then another
reserve within the same source authority and bounded response locality. It uses
the existing friendly-only defensive route admission and physical response orders.
The existing four-cell response radius and 32-tick route horizon remain bounds.
Every donor's removal is checked across all supported windows. It must preserve
existing minimum present coverage, and must not worsen an existing deficit. A
replacement merely on its way does not justify removing the last physical cover.

Reserve percentages are targets. A gap repair can commit reserves regardless of
the desired percentage, and reserve replenishment waits while minimum coverage
is deficient. Insufficient force leaves an explicit coverage/reserve deficit.
The planner cannot invent power or borrow another source's participants.

Successful repairs retain a small `CoverageAssignment` keyed by UnitId. This
keeps the defender on its useful duty after the temporary response ends. Existing
valid assignments, retained response ownership and incoming-route observations
prevent repeated reshuffling. Small spacing/strength changes do not create new
gap missions. An obsolete, displaced or failed duty releases its ownership;
accepted transfer to another mission/reserve retires the old duty exactly then.

## Operational reintegration

`OperationalReintegration` retains an ordered pending UnitId set and the last
arbitration decision. Existing readiness/order/combat/mission notifications enqueue
release work; the fixed-tick consumer resolves current source responsibility.
There is no periodic scan for idle battalions.

Active manual Move/Attack/Shift queues remain excluded. Valid explicit player
offensive intent and current automatic ownership retain priority. Otherwise the
current owner is notified to consider a real coverage deficit, offensive
participation, reserve deficit, ordinary deployment or stable standby. This
dispatch reuses the existing planners and single resolved assignment/controller
indexes rather than creating a second HQ order engine.

Response completion, retention expiry, offensive controller/task release,
fallback completion/cancellation/supersession and invalidated coverage duty all
enter this path. A completed player offensive preserves its authored objective
and history but no longer reserves the whole source. Planned and paused player
intent still does. Victors can therefore repair the enlarged frontage or refill
reserves when coverage is sufficient, without deleting the completed objective.

A completed fallback continues to define rear responsibility for its snapshot,
including participants released from its temporary movement. When a manual queue
and retention lease end, ordinary deployment cannot reclaim that unit for obsolete
forward contact. Current defence/reserve planning can reuse it, or leave it in
stable local standby; the fallback movement never silently reclaims it.

## Fallback selection, compromise and supersession

Click within 14 screen pixels of a rendered fallback polyline, or select its
owning formation and choose the current fallback entry in Defensive Operations.
The panel displays the stable plan ID, phase, predecessor/successor and segment
compromise reason. Map selection consumes the click before ordinary map orders.

**Replan** authors a successor using `SupersedeFallbackLine`. The command validates
the complete current-authority proposal before touching the predecessor. Accepted
replacement allocates a new ID, marks the old plan Superseded, switches the single
current-source index, removes old watches and cancels only active movements that
carry the old plan ID. Manual releases carry forward. Previous participants are
queued for current-authority reassessment. A Planned predecessor yields a Planned
successor; an executing/suspended/completed predecessor yields Preparing intent.
Rejected proposals leave the existing plan and orders unchanged.

Destination validation distinguishes hostile control (`DestinationLost`), hostile
occupancy/invalid terrain (`DestinationCompromised`), an enemy overtaking the rear
side (`EnemyReachedLine`) and lost friendly routing (`RouteLost`). Normal forward
enemy adjacency is allowed. Full active route cells are part of local inputs and
watches. Relevant destination changes can latch compromise and stop owned work
immediately, without running a route search in the notification. Planned intent
can show a reason without acquiring movement ownership. Execution remains gated
by the ordinary friendly-entry validator.

Manual plans suspend visibly and can be superseded immediately. Explicitly permitted
automatic plans also hold/suspend on compromise; no additional automatic retreat
search is introduced. Current multi-component or unresolved responsibility still
fails closed. A valid successor uses current topology, not obsolete predecessor
component IDs. Neither planner manufactures rear contact edges.

The [defensive encounter milestone](defensive-encounter-v1.md) separates this
permission from Preserve Line: automatic creation requires the explicit
Allow local withdrawal policy.

## Offensive Enemy Handling

The mouse control belongs to each `OffensivePlan` and crosses
`SetOffensiveEnemyHandling`. Balanced is the deterministic default, including
deserialization of older plans. The main objective remains at the top of the
inspector, together with task counts and participants continuing toward it.
Advanced details show individual task IDs and required/assigned containment power.

| Policy | Local behaviour |
| --- | --- |
| Objective Priority | Minimal safe local containment; only a very cheap bounded single-unit reduction can divert from the main objective |
| Balanced | Favourable small reductions, bounded to at most two participants and half the available force |
| Reduction Priority | A larger local reduction cohort within posture/commitment limits, while retaining available main-objective participation |

Versioned rules discover groups within two cells of current participants, with a
one-cell observation shell, at most seven hostile cells per complete group and
two retained tasks. Groups must be locally proven separated by friendly territory
or exact map absence; incomplete local searches cannot claim separation. Unrelated
distant enemies are not candidates. Tasks are stable plan-scoped identities with
Contain/Reduce roles and explicit participant snapshots. Existing valid task
participants receive continuity preference. Unsafe donor removal is rejected.
Insufficient containment power remains visible rather than being invented.

Containment uses Hold/assignment machinery. Actual reduction uses the ordinary
Offensive Execution coordinator, estimator, attack admission, shared combat and
movement ownership. An explicit retained task is the narrow exception allowing
its own participants to attack its current secondary-component target. It does
not extend general offensive lineage or grant exploitation to containment.
Failed-contact latches still require explicit reactivation; changing policy or
releasing a task cannot silently retry failed attackers.

When the hostile group disappears, task ownership ends and participants enter
normal reintegration. A bounded friendly bridge within two cells can reconnect
an off-lane victor to its immutable main-objective lane. Main objective cells,
lane, plan lifecycle and original exploitation depth limits remain unchanged.
There is no separate combat engine, whole-map hunting or objective replacement.
An HQ-only remnant cannot retain a combat containment task after the last hostile
combat-capable unit disappears. Existing terrain/control and noncombat state are
left intact.

## Performance and authority

All policies and supersession cross serializable commands. Unit, Formation,
frontline, fallback and task identities are stable. New retained duty, queue,
task, policy and allocator state supports serialization/equality; no Bevy timer,
selection or render order controls decisions. Source authority and current
effective membership are used without new nominal-echelon switches, including
for future capable ad-hoc formations.

Coverage uses existing source-local dirtying, deployment/topology revisions and
coordinate subscriptions. Reintegration drains only notified UnitIds. Enemy-task
observations extend the existing bounded offensive subscription/input equality
mechanism. Fallback watches current targets and actual route cells. The work
counters include coverage evaluations/repairs and reintegration, alongside
existing defensive, offensive and fallback counters. No full-map per-tick planning
scan was added. Very long sources still merit profiling before per-window queues
or more aggressive caching are introduced.

## Completion checklist and verification

The sections above cover the requested twenty completion topics: (1) uncertainty
about the specific visual holes, (2) identified coverage/lifecycle causes,
(3) bounded coverage model, (4) reserve priority, (5) reintegration arbitration,
(6) lifecycle wakeups, (7) selectable fallback lines, (8) compromise handling,
(9) transactional successors, (10) per-plan policy, (11) three policy behaviours,
(12) subordinate tasks, (13) return to main duty, (14) manual priority,
(15) capability-based authority, (16) deterministic command/state boundaries,
(17) local work, and (18-20) verification/native evidence/limitations below.

Final automated verification passed:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check <file>` for every path in `target/cohesion-v12-verification/included-files.txt` | All 22 included files passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 919 passed, 0 failed: app 345, core 43, mapgen 1, sim 530 |
| `git diff --check` | Passed; Git emitted existing CRLF-to-LF normalization notices |

The milestone adds 39 tests: ten coverage/reintegration, fourteen enemy-task,
nine fallback simulation and six app/UI tests. Deterministic integration exercises
actual movement/combat, clone equivalence, serialization, negative/local bounds,
manual queues, stable duties, work suppression and task release. Existing
performance tests retain their exact equality/decision assertions. The profiled
tick helper now includes the new release stage and existing fallback/defence
stages so it still matches the real tick. An existing readiness test anchors its
revision comparison after the now-relevant local task observation, preserving
the exact one-revision readiness change and zero route/intent-write assertions.

The final full-suite log is `target/cohesion-v12-verification/workspace-tests.log`.
Native verification also passed. An existing `target/debug/ech_app.exe` process
held that executable, so verification used an alternate output without disturbing
the user's running process:

| Command | Result |
| --- | --- |
| `cargo rustc -p ech_app --bin ech_app -- -o E:\Project-Echelon\target\cohesion-v12-native\ech_app.exe` | Built successfully; only rustc's two alternate-output adaptation warnings |
| `$env:ECH_COHESION_UI_PROBE='1'; & 'E:\Project-Echelon\target\cohesion-v12-native\ech_app.exe'` | Exit 0; policy buttons changed Balanced to Objective Priority to Reduction Priority to Balanced while preserving objective cells |
| `$env:ECH_DEFENCE_UI_PROBE='1'; & 'E:\Project-Echelon\target\cohesion-v12-native\ech_app.exe'` | Exit 0; coverage overlay and physical fallback supersession through Complete |
| `python target/cohesion-v12-verification/convert-captures.py` | Converted the native PPM captures to ten full-size PNGs for inspection |

Probe flags were used separately and removed afterward. These debug-only probes
exercise real Bevy button components, the command queue and the native renderer;
they do not establish physical OS mouse playtesting. The near-line mouse-selection
test separately uses real Window/Camera projection with a ten-pixel click offset.
No verification process remains running.

Final visually inspected artifacts:

- `target/cohesion-v12-verification/offensive-90.png`: readable policy controls,
  unchanged main objective and task/participant summary. Long captions initially
  wrapped; shortened Objective/Reduction captions now fit, with full policy names
  retained in the inspector/tooltips. Native verification was repeated after this
  correction, followed by the final required suite.
- `target/cohesion-v12-verification/defensive-panel-220.png`: fallback #2 Executing,
  replacing #1, Coverage 0/1 and one orange gap marker during withdrawal.
- `target/cohesion-v12-verification/defensive-panel-310.png`: fallback #2 Complete,
  Coverage 3/3, no thin/open/critical gaps and reserve power 20 against target 18.

Early capture frames include shader warmup and are not offered as final visual
evidence. Native policy verification used a Planned offensive; actual reduction
combat and return-to-objective behaviour are verified by simulation integrations.
No map-generation behaviour changed, so `cargo run -p ech_mapgen` was not run.

## Remaining limits and confirmations

Coverage span/load tuning is provisional and needs larger native playtests.
The original reported battlefield was not supplied for exact reproduction.
Insufficient strength, capacity, local route bounds or unresolved authority can
leave a visible gap or suspension. Retained coverage duties are local operational
assignments, not an extra combat range model. Fallback remains parent-owned and
requires one resolved component. Automatic compromised fallback holds; no broad
alternate-line search or subordinate negotiation was added. Reduction is a small
local task mechanism, not a complete pocket doctrine. Networking/save transport,
supply, logistical isolation, attrition penalties, surrender and strategic AI
remain outside scope.

Committed topology is not manipulated to fill visual holes. Repairable Critical
gaps outrank unnecessary reserve retention. Released temporary ownership notifies
current operational authority instead of leaving a permanent orphan controller.
Successor fallbacks replace obsolete intent, and compromised destinations cannot
receive automatic hostile entry. Reduction tasks never replace the main authored
objective; counter/reduction attacks use Offensive Execution. Geometric separation
has no supply or surrender effect. Manual orders remain authoritative. No new
nominal-echelon switch or full-map per-tick planner was introduced.

## Changed files

New V1.2 files:

- `crates/ech_sim/src/cohesion.rs`
- `crates/ech_sim/src/state/cohesion.rs`
- `crates/ech_sim/src/state/cohesion_tests.rs`
- `crates/ech_sim/src/state/enemy_handling.rs`
- `crates/ech_sim/src/state/enemy_handling_tests.rs`
- `crates/ech_sim/src/state/fallback_v12_tests.rs`
- `docs/operational-cohesion-v1.2.md`

Updated for V1.2:

- `README.md`
- `crates/ech_app/src/clock.rs`
- `crates/ech_app/src/defensive.rs`
- `crates/ech_app/src/offensive.rs`
- `crates/ech_app/src/toolbar.rs`
- `crates/ech_sim/src/defensive.rs`
- `crates/ech_sim/src/fallback.rs`
- `crates/ech_sim/src/diagnostics.rs`
- `crates/ech_sim/src/lib.rs`
- `crates/ech_sim/src/offensive.rs`
- `crates/ech_sim/src/orders.rs`
- `crates/ech_sim/src/state.rs`
- `crates/ech_sim/src/state/defensive.rs`
- `crates/ech_sim/src/state/fallback.rs`
- `crates/ech_sim/src/state/fallback_tests.rs`
- `crates/ech_sim/src/state/frontage_topology.rs`
- `crates/ech_sim/src/state/offensive_execution.rs`
- `crates/ech_sim/src/state/offensive_planner.rs`
- `crates/ech_sim/src/state/offensive_reserves.rs`
- `crates/ech_sim/src/state/offensive_performance_tests.rs`
- `docs/architecture.md`
- `docs/prototype-scope.md`
- `docs/defensive-operations-v1.1.md`

Other pre-existing V1/V1.1 work remains in app `frontline.rs`, `main.rs`,
`operational_ui.rs`, `selection.rs`, simulation `state/continuity.rs`,
`state/defensive_tests.rs`, and `docs/defensive-operational-v1.md`. No user work was
discarded, no commit was created, and dependency manifests/pinned versions are
unchanged. Ignored `target/cohesion-v12-verification/` artifacts contain logs and
captures rather than repository source changes.
