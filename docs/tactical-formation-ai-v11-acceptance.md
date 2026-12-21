# Project Echelon · Tactical Formation AI V1.1 acceptance

[Five player exercises and screenshots](tactical-formation-ai-v11.md) ·
[Implementation](architecture.md#tactical-formation-ai-v11) ·
[Changed files](evidence/tactical-formation-v11/files.txt) ·
[Commands](evidence/tactical-formation-v11/commands.md)

## Scope and baseline

The development branch is `Tactical-Formation-AI-V1.1`. At the start of the
work, local and remote main pointed at
`a64386350068317ffeaaea2a33760316ba270f15`, the integration of PR #12.
Its second parent was `d6ae17486475217dc0a1a728f07f6ca9a605b95c`, with the
same tree. V1 was already integrated. The branch starts there. No main merge,
asset generation, new dependencies or player save edits were part of this work.

Four specialists were requested as `gpt-6.2-sol` with high reasoning.
The available model list and accepted launches matched those settings.
There was no requested fallback or nested delegation. The service exposes
the requested launch settings without independent backend attestation.
Read-only audits preceded the shared contracts and isolated worktrees.
The lead integrated reviewed files, coordinated builds, implemented gesture
sampling and point-advance changes, ran the desktop and native routes, and
owned acceptance.

| Specialist | Contribution |
| --- | --- |
| A | Reporting-only admission, real Army Groups, compatible operations, pending handoffs and the shared superior march regression |
| B | Piacenza investigation, sector-aware placement, legacy policy guard, sparse contact fallback, strength and breach checks |
| C | Tray, portraits and HQ actions, contextual controls, browser openings, review of press and release handling |
| D | Independent before/after instrumentation, process replay, point sweep, active transfers, input profiles and authority review |

No original Piacenza or hostile-point save, tick or exact hex was available.
The following cases isolate observable failures in fresh manual Free Play.
They cannot identify a particular player's original session.

## Command creation and transfers

The [matched live command traces](evidence/tactical-formation-v11/creation.json)
start with two independent Divisions on the same side, two active orders and
one tick of movement. On V1, A rejected formation 110 and B rejected 210
with `OperationalConflict`. The old rejection left the original game intact.
On V1.1 both countries could form Corps 20049 with one new physical HQ.
Both new HQs started with zero staff. Every pre-existing unit, destination
intent, order, lease, engagement and retained march matched its pre-command
state. All 20 march participants arrived on both sides. Twelve A and 20 B
participants changed position. Members already at their assigned destination
did not have to move to count as arrived.

In the native route, select Divisions 110 and 130 on A, or 210 and 230 on B.
Right-click (−5, 1) or (9, −3), then form a Corps, an Army and an Army Group
before resuming. Verify 18 effective Battalions, two distinct original orders
and a physical Group HQ. Select the Army, use **U**, confirm, then select
that independent Army and Ctrl-right-click the Group portrait. The
[review](evidence/tactical-formation-v11/transfer.png) lists both retained
march duties. Confirm again and resume. Both commands had physically arrived
by the sampled ticks 142 on A and 131 on B.

The simulation tests also cover creation during defence and combat, active
Army sectors, reassigned and removed organic members, temporary attachments
and expiry, existing ad hoc groups, country authority, placement and personnel
failures. Moving a report does not automatically staff a receiving mission.
Pending reviews protect incoming and outgoing branches, including organic
return. A manual combat override can remove one Battalion's march lease while
its peers and physical HQ still have their superior's orders. A handoff that
would release those leases waits for combat. After release, only the departed
members lose the old superior's leases. Compatible internal marches and
combat remain active.

The old manual-combat regression expected every such report to wait.
Its Division owns the local attack and the other Battalion's manual order
outright. That test now requires immediate attachment and detachment with
identical combat, orders and physical units. The separate mixed-lease test
requires a pending ticket and checks precisely which orders survive release.

## Drawing and input

The [native event record](evidence/tactical-formation-v11/native.json)
contains the individual steps. In A and B, Ctrl-click proposed
[87 connected edges](evidence/tactical-formation-v11/connected.png).
Ctrl-Z restored zero. A press and release delivered together and an
independent two-sample offset drag each produced 16 edges. After confirmation
at least eight positions were physically occupied. [Leave frontline](evidence/tactical-formation-v11/release.png)
removed the mission and retained the Corps reporting relationship.
The component, clipping, overlapping counter, zoom, endpoint, incomplete
draft, focus and popup checks exercise the retained UI and exact graph.

A separate Windows desktop input run opened the 1280-wide game, clicked
the independent badge and a Division, selected all five commands and confirmed
one Corps with 34 Battalions. At macro zoom a fast desktop drag exposed a
confirmable one-edge fragment. Input now reads the ordered Bevy window events,
including the real press, release and Ctrl state. A Freehand seed alone stays
incomplete. The recheck uses the window-event regression and native Bevy
routes. Desktop testing stopped when focus changed. A full hardware mouse
and keyboard pass, including Ctrl combinations, remains unverified.
The native routes inject framework input into real rendered controls.
They do not directly create formations, assign missions or resolve combat.

## Rear duties at Piacenza

The [200 paired Battalion observations](evidence/tactical-formation-v11/piacenza.csv)
cover ticks 0, 200, 600 and 700 on each side. Create a Corps from
110/112/115/130 or their B counterparts. Draw the northeast and east edges
of (0, −3) through (0, 0) on A, or reverse them on B. This gives four A
positions and five B positions. At tick 600, each side had four members in
a coherent Corps reserve. A had 17 surplus support duties and B had 16.

The clearest displaced group was B 2004–2009. These six were **rear support**
for Division 210's sector at (1, −4) and (1, −3). V1 placed them at r = −1
through 2. The new placement spans r = −6 through −3. The separate reserve
Brigade 215 changed its anchor from (3, −3) to (3, −1). Suitable positions
remained stable. For each side, all 25 duty, position, destination and
status records at 600 matched 700. The tests also cover Division and Army
ownership, endpoint edits, available terrain between sampled anchors, blocked
retries, save continuation and the old deployment version. This is a local
placement rule. It does not require symmetry across the Corps front.

A separate [A 2nd Division inspector run](evidence/tactical-formation-v11/rear-duty.png)
at tick 601 showed 1020–1022 forward and 1023–1028 at rear-support
destinations. It establishes these units' duties in that run. It cannot
establish whether the originally reported stationary Battalion ever moved.

The default breach test now gets help from reserve 1005 at tick 127.
Under an explicit all-forward policy the warning remains unmet. Both
variants lose the target at 165 and redirect a reinforcement at 166.
Physical arrival occurs at 184 with reserves and 192 without. One supporting
Battalion in the earlier strength demonstration also left the radius-one
observation area. Extending the opposing demonstration's frontage by one
row restored a below-parity example. The [updated review](operational-ai-v31.md)
measures 84 against 110 before reinforcement, with 108 against 100
available locally afterwards. The strength formula and national policy
stay unchanged.

## Hostile point reliability

[All 96 matched cases](evidence/tactical-formation-v11/reliability.json)
use the same starting authority, mirrored coordinates and actual Division,
independent Regiment and Brigade commands. Twelve B points exceeded local
scope on both builds. Among 84 admitted orders V1 secured 46 and V1.1
secured 60. All 46 previous successes still succeeded. The A total went
from 26 to 32 and B from 20 to 28. All 60 secured outcomes had friendly
control and a participating physical holder. All 96 HQ checks passed.
There were 23 cases with contact and ten with contact on the target
on both builds. At the 480-tick cutoff, two remained capturing and 22
were waiting. Seventeen waited to protect coverage, three retained failed
contact, one lacked attack strength and one was outside local scope.

| Continuous native input | Physical observation |
| --- | --- |
| A 112 → (3, 0) | V1 still reported Capturing at 484 with enemy control and no holder. V1.1 showed a donor gap at 481 with the point still hostile. |
| B 212 → (−2, 0) | V1 waited at 480. The candidate had B control and a participating holder by the native observation at 129. |
| A 112 → (3, 5) | V1 still had no holder at 480 in the sweep. V1.1 [secured the point](evidence/tactical-formation-v11/advance.png) by the native observation at 168. |
| A 110 → (1, 2) | Actual combat by tick 83 and A occupation by 197. |
| B 210 → (−1, −2) | Actual combat by tick 48 and B occupation by 125. |
| Army flow A and B | March, attack, interrupt one participant manually, save in combat, reload and continue. A restored at 264 and matched at 288. B restored at 218 and matched at 242. Both overrides physically arrived. |

Native ticks record the first sampled frame meeting the assertion. The
deterministic sweep reads every tick. Widening all approaches left no safe
donor in some open salients. Narrowing every approach also lost three
previously successful defended points in a trial. The shipped approach
retains mutual support on occupied approaches and limits frontage on open
ones. Existing safety holds, override priority and failed-contact latches
remain authoritative.

## Work and timings

Unless stated otherwise, timings below are milliseconds on the same Windows
host. Each cell gives **median / p95 / p99 / maximum**. This is a local
comparison. Scheduling, GPU load and compiler caches can affect the tails.
Checks assert authority, work bounds, physical outcomes and repeatability.
No machine-specific latency threshold gates play.

### Drawing

The installed-map harness exercised both countries at two zoom levels,
1280 × 720, with 16 combinations of gesture, side and scale. These are
pooled warm debug update samples. The [per-case record](evidence/tactical-formation-v11/reliability.json)
also lists first-stroke timing, revisions, ordered edge coordinates, sample
counts and solver counters. Every dense, sparse and two-sample gesture
kept the same 16 ordered edges. Ctrl-click expanded the same seed from
one edge to 87. The additional work is isolated to proposal construction.
The measured gestures performed zero movement searches, projections,
offensive reconsiderations or HQ solves in the simulation.

| Gesture | Samples per build | V1 | V1.1 |
| --- | ---: | --- | --- |
| Dense | 816 | 0.315 / 0.414 / 0.481 / 1.447 | 0.271 / 0.334 / 0.369 / 0.508 |
| Sparse | 288 | 0.320 / 0.390 / 0.427 / 0.455 | 0.278 / 0.348 / 0.377 / 0.403 |
| Two samples | 144 | 0.330 / 0.443 / 0.508 / 0.519 | 0.259 / 0.389 / 0.429 / 0.438 |
| Ctrl-click | 96 | 0.274 / 0.342 / 0.419 / 0.419 | 0.507 / 0.833 / 0.890 / 0.890 |

### Reporting changes during mass movement

Each size used one warmup and two timed repetitions, 280 ticks and up to
32 roots per reviewed command. The [paired traces](evidence/tactical-formation-v11/reliability.json)
record matching work, authority, all arrival counts and zero ending
movement backlog. Admission includes validation and publication. The
preview is timed separately. No reporting batch performed a route search
or a frontline reconciliation. Peak working set is in MiB.

| Physical units | Active Divisions | V1 admission | V1.1 admission | Peak V1 → V1.1 |
| ---: | ---: | --- | --- | ---: |
| 1,002 | 20 | 4.60 / 5.75 / 5.75 / 5.75 | 4.49 / 5.35 / 5.35 / 5.35 | 24.9 → 25.1 |
| 5,002 | 100 | 37.84 / 40.45 / 40.45 / 40.45 | 40.61 / 47.74 / 47.74 / 47.74 | 91.6 → 91.1 |
| 10,002 | 200 | 93.71 / 99.09 / 102.59 / 102.59 | 92.05 / 97.39 / 101.28 / 101.28 | 179.9 → 181.2 |
| 20,002 | 200 | 199.90 / 207.87 / 212.45 / 212.45 | 197.20 / 207.27 / 208.65 / 208.65 | 309.6 → 309.0 |

The 5k run was slower. At 20k the preview was 0.270 / 0.321 / 0.322 /
0.322 ms, while the expensive part remained the full structural OOB
validation and publication once per accepted batch. This can cause a
visible pause in a stress workload. A 20k run issued 16 commands covering
400 reporting changes with 288,000 summary-unit visits. Normal ticks
remain incremental. The scale harness uses the same data and actions
on V1 and V1.1. It measures compatible transfers without an existing
pending transaction. Pending and contested transfers have separate tests.

### Contact and movement at scale

The [active tactical comparison](evidence/tactical-formation-v11/tactical.json)
pools two 96-tick runs per size. The starting game, map, command counts
and participants matched. The retained policy changed the post-command
digest at all five checkpoints per size. The other checkpoint fields,
work counters, contact counts and loan expiries agreed. At 20k there
were 18 battles, 16 at point objectives, 74 combat ticks and movement
by 81 of the 146 point participants.

| Physical units | V1 tick | V1.1 tick | Peak working set in MiB |
| ---: | --- | --- | ---: |
| 1,000 | 0.659 / 2.502 / 4.421 / 4.868 | 0.628 / 2.386 / 4.205 / 4.441 | 12.8 → 12.6 |
| 5,000 | 0.955 / 5.498 / 11.045 / 11.780 | 0.855 / 5.254 / 9.556 / 9.932 | 21.4 → 21.5 |
| 10,000 | 1.338 / 8.265 / 20.619 / 22.876 | 1.265 / 7.568 / 18.693 / 21.485 | 32.3 → 32.5 |
| 20,000 | 1.518 / 10.802 / 39.806 / 43.574 | 1.381 / 10.126 / 36.051 / 37.020 | 54.2 → 55.9 |

The [standard workloads](evidence/tactical-formation-v11/regression.json)
include congestion and group marches with and without a shared choke.
These use the median of the two run statistics and the higher maximum.
All 1,785 authority samples, outcomes, work and restart records matched.
All 20,000 congestion units arrived. In the 20k march, 2,000 members
moved and the movement backlog cleared at tick 200.

| Active ticks | V1 | V1.1 | Peak working set in MiB |
| --- | --- | --- | ---: |
| 2k choke | 1.422 / 3.791 / 4.950 / 5.184 | 1.391 / 3.805 / 4.920 / 5.035 | 56.1 → 56.1 |
| 20k march | 1.306 / 6.039 / 11.227 / 47.861 | 1.069 / 5.155 / 5.408 / 23.840 | 174.0 → 177.2 |
| 20k congestion | 4.949 / 60.916 / 60.916 / 61.496 | 4.816 / 59.416 / 59.416 / 59.697 | 100.2 → 100.2 |

### Multiple fronts and intelligence

These are whole-tick distributions over three measured repetitions each.
All three agreed on every work column within each build. The evidence
includes all 17 cases with component timings, trace hashes, first and last
divergences, changed work columns, peak and ending queues and the eight
slowest ticks. The largest frontage worker peaked at 25.7 → 25.9 MiB.

| Workload | V1 | V1.1 |
| --- | --- | --- |
| One front | 0.006 / 0.856 / 1.748 / 2.350 | 0.006 / 0.856 / 1.771 / 2.377 |
| Three fronts | 0.377 / 3.891 / 4.839 / 6.273 | 0.387 / 3.913 / 4.939 / 6.262 |
| Five fronts | 1.113 / 5.302 / 6.333 / 7.305 | 1.212 / 5.055 / 6.186 / 7.144 |
| Milan | 1.400 / 4.289 / 6.280 / 7.074 | 1.435 / 4.229 / 6.066 / 7.044 |
| Dual V3 | 1.897 / 4.563 / 6.933 / 10.743 | 1.846 / 4.095 / 6.457 / 7.542 |
| V3.1 A | 0.257 / 2.140 / 3.375 / 4.216 | 0.255 / 2.070 / 3.265 / 4.086 |
| V3.1 B | 0.084 / 1.887 / 3.335 / 7.737 | 0.084 / 1.808 / 3.015 / 5.282 |
| Synthetic 5,125 units and 12 fronts | 0.312 / 4.971 / 12.139 / 61.084 | 0.313 / 4.925 / 11.967 / 58.472 |

The strict cross-version comparison stopped at **Breakthrough**. Fresh
manual deployments now persist policy 3. Across all 7,835 states, 4,865
were identical and 2,970 changed on the nine installed-map manual fronts.
The six national-opponent and two synthetic cases matched exactly.
The same-policy control below separates placement changes from other work.

Five changed traces had identical work. The remaining four changed the
following route counts. No battle count or ending queue changed.

| Case | Searches | Nodes |
| --- | ---: | ---: |
| Breakthrough | 179 → 161 | 3,270 → 2,499 |
| Five fronts | 1,767 → 1,835 | 23,925 → 26,052 |
| Rejoin | 649 → 648 | 5,368 → 5,357 |
| Dual V3 | 775 → 754 | 11,912 → 10,050 |

The extra work on five fronts included 707 → 720 offensive and 751 → 767
defensive reviews. Both ended with five routes and no pending frontline
reviews. The median rose 0.099 ms while the p95 fell 0.247 ms.
Breakthrough required six more defensive reviews.

Both intelligence suites matched in ordinary Free Play and all four
synthetic sizes. Their manually authored 81-unit Army attack changed in
both variants. Over 384 ticks, child visits rose from 1,038 to 1,075 and
unit visits from 9,202 to 9,282. With intelligence enabled, evaluations
rose from 268 to 283 and summary reads from 822 to 870. Peak evaluations
remained 13 per tick. There were no submissions, requests or ending
backlog. The median of the three runs' tick statistics was
0.099 / 1.327 / 2.910 / 4.262 → 0.093 / 1.301 / 2.868 / 5.435 ms.
The intelligence worker peaked at 93.2 → 93.0 MiB.

### Isolating the policy change

A detached V1.1 control disabled only the new-line staging eligibility
check. This kept newly authored frontages at their old version. All
17 frontage cases and both intelligence suites were rebuilt and rerun.
The already matching candidate congestion, march and choke results were
reused. The unchanged V1 checker then passed all **7,835 states**, every
common work and backlog column, and all 12 intelligence comparisons.
This isolates the observed differences in these workloads to enabling
sector staging. The control was discarded. Rebuilding the shipping
configuration and rerunning both intelligence suites reproduced the
12 candidate outcomes. All timings in this report use the actual V1
and V1.1 profiles.

### Rendered Free Play and battles

The [render report](evidence/tactical-formation-v11/render.json)
includes frame, Update and PostUpdate distributions plus sampled CPU,
memory and authority. The same 600-frame script recorded 240 simulation
ticks and matching starting and ending digests. Idle excludes the first
frame interval. Running visited 18,720 source units on each build, with
zero pixel uploads. Each of the six battle views advanced five ticks
and passed its own authority check.

| Frame interval | V1 | V1.1 |
| --- | --- | --- |
| Idle | 4.592 / 6.255 / 6.660 / 7.723 | 3.637 / 3.992 / 4.159 / 5.933 |
| Pan | 5.635 / 9.086 / 9.688 / 10.356 | 4.016 / 4.469 / 4.659 / 4.663 |
| Browser | 6.041 / 10.856 / 11.794 / 11.871 | 3.862 / 4.877 / 5.321 / 5.954 |
| Running | 5.157 / 6.546 / 7.313 / 7.711 | 4.269 / 4.720 / 4.945 / 6.908 |
| Battle at 1920, closed | 4.909 / 6.360 / 8.218 / 11.136 | 4.123 / 5.434 / 6.412 / 8.848 |
| Battle at 1920, open | 4.456 / 5.662 / 7.105 / 10.124 | 3.868 / 4.649 / 5.221 / 6.310 |
| Battle at 1366, closed | 4.474 / 6.463 / 7.896 / 8.867 | 4.156 / 5.391 / 6.073 / 8.367 |
| Battle at 1366, open | 4.563 / 6.652 / 8.025 / 12.105 | 3.801 / 4.765 / 5.335 / 6.752 |
| Battle at 1366 and 125%, closed | 4.437 / 5.806 / 6.675 / 9.271 | 3.792 / 5.094 / 7.006 / 8.180 |
| Battle at 1366 and 125%, open | 4.439 / 5.779 / 7.351 / 13.374 | 3.760 / 4.762 / 5.948 / 13.791 |

Manual peak working set was 659.4 → 648.5 MiB and battle peak was
750.2 → 748.8 MiB. The 125% closed p99 and open maximum were higher.
These are single paired windows. They establish the observed frame costs
without attributing every timing difference to the code change.

## Verification and remaining limits

- Formatting, direct checks on included Rust, workspace check and strict
  all-target, all-feature Clippy passed. The workspace suite passed
  1,924 tests with 148 opt-in entries. Seven movement regressions, 126
  frontline tests, 34 macro tests and 23 overview tests passed separately.
- Opt-in runs covered all 67 paused review openings, all 30 app checks,
  90 other debug checks, the 30-day roster, three movement checks, the
  optimized opponent and strength suites, five release frontage checks,
  movement and browser timings. Counts overlap across runs. Replay parents
  drive the worker entry points. The historical fixture writer was excluded
  to preserve the archived inputs.
- Legacy runs used the original opponent sample, five archived national
  checkpoints, both older active tactical saves and V1 policy-2 captures
  from A and B. The latter each matched 25 checkpoints including physical
  occupation. Map validation, the grid contract and the bounded Free Play
  launch passed. Optimized builds still emit existing warnings for disabled
  development probes.
- The independent review identified pending receiver and shared superior
  lease gaps. The integration fixed both and added focused regressions.
  The final optimized point and Piacenza outputs matched the earlier
  candidate runs line for line. Mass transfer timing predates the last
  pending guard correction. None of those mass cases had a pending ticket.
- The physical desktop limitation, unmatched original incidents, legitimate
  safety holds, and remaining cost of structural validation at 20k are the
  limits of this evidence.
