# Project Echelon · Tactical Formation AI V1.2 acceptance

**Development branch** `Tactical-Formation-AI-V1.2` from
`b26503b65ceb9899effb5b2d28f8be02ea160185`. The local and remote
main refs agreed before work began. See the [walkthrough](tactical-formation-ai-v12.md),
[verification commands](evidence/tactical-formation-v12/commands.md)
and [complete file list](evidence/tactical-formation-v12/files.txt).

## Piacenza

No original save or exact incident hex was available. The repeatable
failure used the reported formation and operational hierarchy in a new
Northern Italy Free Play game on the installed terrain. The old selection
was a whole command with no individually selected units. The terrain
picker returned the intended hostile cell. The old formation advance
validator could see that the Division was already assigned but had no
way to submit a scoped request on its superior's existing line.

1. Start manual Country A. In the command tray create Corps 1 from
   F110 and F130. Create Corps 2 from F112, F115 and F140. Form
   Army 1 from the first Corps. Select Corps 2, Ctrl-right-click Army 1
   and confirm the reporting change.
2. Select Army 1 and draw its line along the 24 alternating northeast
   and east sides at q = 0, r = −6 through 5. Commit, resume and pause
   after tick 600. Select **A 3rd Infantry Division** in the roster.
   The observed chain was F140 → Corps 2 F20050 → Army 1 F20051.
   The master line was 1 and the delegated line 3. The Division sector
   included (0, 0), (0, 1) and (0, 2).
3. Right-click (1, 0) in Select with no active map tool. Compare
   [before](evidence/tactical-formation-v12/before.png) with the
   [live proposal](evidence/tactical-formation-v12/live.png).

| Observation | V1.1 baseline | V1.2 live A |
| --- | --- | --- |
| Paused click | t603 · F140, 9 Battalions | t602 · F140, 9 Battalions |
| Projected terrain and actual pick | Both (1, 0) · tool None | Both (1, 0) · tool None |
| Dispatch | Already on duty. No receipt, revision 0. Authority unchanged | Approve via Army 1 through Corps 2. No mutation before approval |
| After approval | No approval route | Capture and hold accepted, line 1 revision 1. Army author, Corps executor, participants 1040–1048 |
| Physical result | No attack ordered | At t731, occupied and controlled (1, 0) and (1, 1). HQ at (−2, 2) |

The same live setup on Country B started the request at t606 with F240
and targeted (0, −6). At t732, (0, −6) and (0, −5) had B occupants
and control. Its HQ was at (7, −5). See the
[B capture](evidence/tactical-formation-v12/mirror.png) and
[receipt and state evidence](evidence/tactical-formation-v12/native.json).
Native game speed advances between UI frames. The ticks below are
observation times unless identified as first capture.

## Playable cases

All eight openings start in the ordinary V3 simulation with explicit
country authority. Production Bevy pointer routes use actual projected
positions, rendered controls, selection, command queues and receipts.
The harness sets the camera, browser filters, view and test inputs.
The two live routes above also create the hierarchy through the UI.
The reference runs below are the native3 cases in the linked record.

| Case | Initial state and action | Verified outcome |
| --- | --- | --- |
| [Vacant](evidence/tactical-formation-v12/vacant.png) | t0 · F112 → (1, 0) | Immediate line 1 acceptance. Physical A capture at observation t80. Running variant reached the same result at t108. |
| [Defended](evidence/tactical-formation-v12/defended.png) | t0 · F110 → (1, 2) | Real combat observed. At t138 A held (1, 1) and (1, 2). |
| [Piacenza](evidence/tactical-formation-v12/delegated.png) | t600 · F140 → (1, 1), approve | 9/9 eligible on retained line. At t724 A held both cells. [Reload](evidence/tactical-formation-v12/restored.png) restored exact authority. |
| [Broad](evidence/tactical-formation-v12/broad.png) | t0 · F110 → (2, 5) | Explicit Broad accepted. At t130, physical gains on (1, 5), (1, 6), (2, 5). |
| [Concentrated](evidence/tactical-formation-v12/concentrated.png) | t0 · F110 → (2, 5) | Explicit Concentrated accepted. Same three cells occupied at t132. Distinct concentration and shoulder timing below. |
| [Out of sector](evidence/tactical-formation-v12/refusal.png) | t600 · F140 → (1, −4) | Refusal named responsible command, count, target and options. [Two superior reviews](evidence/tactical-formation-v12/superior.png) yielded an 18/34 Army draft. Rendered Cancel preserved exact state, queue and receipt revision. |
| [Loans](evidence/tactical-formation-v12/loan.png) | t48 · 1020 and 1021 → F110 at (−5, −1) | Chooser distinguished F110 and F115. Created group 1, updated to retain only 1021, [dissolved](evidence/tactical-formation-v12/returned.png). Single loan also passed. Units, original parents and selection checked. |
| [Transfer](evidence/tactical-formation-v12/transfer.png) | t12 · marching F110 → Corps 2 F20050 | Handoff 1 completed. HQ 2592 was at (−7, −3). Orders, leases and organic parent held. Separate serialized replay of this opening checked all ten participants arrived by t133. |

The [compact test](evidence/tactical-formation-v12/compact.png) at width
1280, scale 1.25 in Formations view exposed the roster and clicked the
actual F140 row before approval. It held both cells at t721. The regular
trials used the Tactical view at 1920 width. The legacy compatibility
routes additionally exercise the macro overview, U, V, manual intervention,
shared combat, active assignment, HQ stacks and command portraits.

### Windows input

An isolated 1280-wide debug game was operated through Windows mouse input
without the Bevy input injector. The inspector showed nine Battalions
and assignment under Corps 2. A right click at (1, −3) displayed a
specific refusal. A click at (1, 1) opened the correct 9/9 draft.
**Approve advance** showed an accepted receipt at paused tick 600.
After Resume at speed four, two blue counters advanced across the old
boundary. The session was paused and closed. Desktop interaction checked
the visible workflow. The programmatic assertions independently checked
controller, occupants, HQ and state. Multi-key gestures and the B-side
cases used native framework input. The saved screenshots are renderer
captures from those native routes. No physical human playtest is claimed.

The desktop also exposed the old command card's misleading “No front”
for a participating child. The card now checks the effective parent's
actual participating roster. The [corrected card](evidence/tactical-formation-v12/card.png)
and inspector agree. Both relevant review openings assert the text.

## Simulation evidence

The mirrored regression issues the country command at exactly tick 600,
then checks occupancy, combat indexes and equality with the decoded game
after every tick through 120 additional ticks of possession. A separate
process restores the V14 bytes and compares the final canonical digest.
[Replay and holder details](evidence/tactical-formation-v12/physical-replay.json)
include the exact digests.

| Division | Target | First physical capture | Secured with occupant |
| --- | --- | --- | --- |
| F140 | (1, 1) | 635 | t755 · 1045 |
| F240 | (0, −6) | 631 | t751 · 2044 |

The four explicit-mode tests start at tick 0. Timing is the first
observed physical holder for each terminal. “Together” records the
assertion with both held. Every case observed a reserve of one, a safe
rear HQ and an equal restored plan.

| Formation and mode | Central assignments | Shoulder and first holder tick | Tip and first holder tick | Together |
| --- | ---: | --- | --- | ---: |
| F110 Broad | 5 | (1, 6) · 100 | (2, 5) · 125 | 126 |
| F110 Concentrated | 7 | (1, 6) · 98 | (2, 5) · 125 | 126 |
| F210 Broad | 4 | (−1, −5) · 75 | (−2, −5) · 97 | 98 |
| F210 Concentrated | 7 | (−1, −5) · 81 | (−2, −5) · 95 | 96 |

The separate [32-case sweep](evidence/tactical-formation-v12/modes.txt)
used [this driver](evidence/tactical-formation-v12/modes.rs). Of 32
requests, 27 secured every terminal and four waited at tick 480. Both A
requests at (3, 0) lacked attack strength. The concentrated one had already
taken its shoulder. At (−3, 0) B Broad reported a scope limit and B
Concentrated protected a donor position. B Broad at (−3, −5) had no
suitable related approach and refused at preview. All 31 admitted orders
kept the HQ on friendly ground and out of combat.

### Boundaries and negative cases

- A changed parent line or new manual destination invalidates the reviewed
  command. Renewing the proposal excludes the manual member and preserves
  its destination. An opposing country cannot issue it. A second request
  cannot replace the accepted objective. Sibling orders remain unchanged.
- Direct mode previews run the staged admission checks. Scope revision
  stamps avoid stable-tick sector rebuilds. Terrain search retains the
  travel cost at each cell and step count. A missing shoulder remains
  required. Widening and exploitation check lane, coverage and flank safety.
- Existing tests cover HQ-less organic Regiments, independent Brigades,
  effective attachments and expiry, moving and removed participants,
  mixed handoffs, physical gaps, failed-contact latches, partial progress,
  retreat, supply cuts, isolated pockets, shared engagements, replay and
  paused takeover. Parent defensive safety can still hold an admitted
  member back to cover the executing command's responsibilities.
- One active intent per parent source is deliberate. The scoped route
  requires a single committed open primary. It cannot adopt a pocket or
  unrelated frontage. Auto can keep one effort on a narrow or unstaffed
  front. A shoulder with no remaining eligible holder requires a new
  review. No new administrative transfer or unconstrained autonomous
  attack mechanism was introduced.

## Integration and review

The four named specialists were requested with model `gpt-6.2-sol` and
High reasoning after checking the available models. The spawn requests
were accepted. No fallback was reported. The interface exposes no
independent backend attestation. Work began with parallel read-only audits,
then agreed interfaces and isolated file ownership. No nested delegation
was used. The lead reviewed and integrated the work on the development branch.

| Role | Responsibility and findings addressed |
| --- | --- |
| A · authority | Parent source, delegated executor, participant filtering, stale preview, receiving handoffs, V14 scope and legacy validation |
| B · movement | Directed local lanes, physical coverage, distinct concentration, reserve allocation and V3 widening guard |
| C · controls | Whole-command review, parent selection, exact destination, temporary loans and input capture through button release |
| D · independent verification | Baseline reproduction, native pointer trials and integrated recheck of scope invalidation, release, save restoration and retained shoulder safety |

The first integrated review found that preview could succeed before
the requested mode was proven, a cheap path could consume the remaining
depth budget, and a closing loan dialog could pass its press through
to a counter. All were corrected. The original V14 reload overflowed a
native worker stack. Boxing the nested payload and increasing the worker
stack resolved the reproduced failure. Subsequent native save and reload
checks succeeded. The older rapid probes now cancel the new chooser
before moving an HQ and issuing an exposed-counter assignment.

## Verification

- The complete workspace run passed 1,929 tests. All 155 ignored
  entries were accounted for. The separate passes ran every one of
  the 138 non-worker test cases. Sixteen entries are process helpers
  and one is the historical fixture writer. The writer was excluded.
- Both the ordinary and strict all-feature workspace checks passed.
  Workspace formatting and direct rustfmt checks of included files passed.
  Optimized builds emitted unused debug-probe warnings. The required
  strict Clippy profile was clean.
- UI filters passed 34 macro tests and 23 overview tests. The 30 opt-in
  application tests included the review browser, all 75 openings,
  save identity and restores. The map tool, V3 validation and grid
  contract completed without regenerating terrain. The existing warning
  about 66 unresolved candidate river sides remains. Mandatory Po
  topology was complete.
- The historical runs included manual and opponent checkpoints, tactical
  policies 1–3 and both countries. Policies 2 and 3 each matched 25
  authoritative checkpoints per faction through a physical capture.
  The working saves and profile logs stayed in the scratch area.
  Native input and the two fresh-process tests independently exercised
  the new envelope.
- The browser and simulation passes exercised country takeover, delayed
  counteroffensives, supply, failed contact, partial progress and
  protected handoffs. Both full tactical flow routes restored active
  orders and advanced again. Explicit launch through Cargo passed the
  side A inspector participation route. The B participation route also
  passed.
- All 13 V1.2 native routes passed. The second set passed 11 of 13 on
  its first run. After the rapid probe correction both failed cases
  passed. Earlier and corrected results are retained in
  [native.json](evidence/tactical-formation-v12/native.json).

## Paired release measurements

One Windows machine, matched release workloads, separate processes.
All timing groups below are **p50 / p95 / p99 / maximum** in milliseconds.
Arrows read V1.1 → V1.2. Peak working set is in MiB. These are observed
distributions. Build time, process startup and warm-up are excluded
from frame and tick samples. Host scheduling and rendering outliers can
shift maxima between runs.

### Simultaneous tactical operations

Two runs of 96 measured ticks per size, independent of rendering.
Every case used two defensive commands, real temporary loans and expiry,
point attacks and simultaneous combat. The synthetic stress map has no
supply simulation. The ordinary V3 campaign tests include supply.
[Detailed measurements](evidence/tactical-formation-v12/tactical.json)
include preview, admission, tick distributions, work, memory and trace
differences at all five checkpoints per run.

| Units | Point commands | V1.1 tick ms | V1.2 tick ms | Peak MiB | Searches / nodes | Route proposals reused |
| ---: | ---: | --- | --- | --- | ---: | ---: |
| 1000 | 4 | 0.629 / 2.437 / 4.389 / 4.799 | 0.634 / 2.456 / 4.307 / 6.362 | 12.7 → 13.3 | 42 / 299 | 0 |
| 5000 | 8 | 0.869 / 5.387 / 10.580 / 10.873 | 0.923 / 5.387 / 9.796 / 9.957 | 21.9 → 24.2 | 74 / 527 | 0 |
| 10000 | 12 | 1.292 / 7.867 / 20.179 / 21.206 | 1.368 / 7.737 / 19.214 / 19.747 | 32.1 → 35.8 | 106 / 754 | 0 |
| 20000 | 16 | 1.454 / 10.735 / 39.206 / 39.693 | 1.397 / 10.384 / 37.358 / 38.057 | 55.7 → 62.0 | 138 / 984 | 0 |

Every repeated run was internally deterministic. Initial states before
orders matched. After ordering, the retained tactical policy and selected
scope change the canonical digest. That was the sole differing trace field
at ticks 0, 24, 48, 72 and 96 for every size. All counts, work counters
and loan work matched. The 20k case admitted 146 point participants,
moved 81 physically and peaked at 18 simultaneous combats. These short
stress runs measure active work. They do not establish eventual capture.
At 20k, median preview cost was 16.09 → 14.34 ms and admission
16.53 → 14.47 ms. These one-off costs are separate from tick time.
The proposal reuse counter stayed at zero in this particular workload.
The march measurements below exercise shared routing directly.

### Existing Free Play and frontline workloads

The [regression comparison](evidence/tactical-formation-v12/regression.json)
includes three runs of each active case, separate march and congestion
workers, intelligence, sampled memory and backlog checks. The historical
field names end in _ns. The comparator reports their values in milliseconds.

| Profile | Samples | V1.1 tick ms | V1.2 tick ms |
| --- | ---: | --- | --- |
| Fronts-1 | 1152 | 0.006 / 0.867 / 1.787 / 2.319 | 0.006 / 0.849 / 1.759 / 2.501 |
| Fronts-3 | 1152 | 0.384 / 3.972 / 4.973 / 6.707 | 0.384 / 3.940 / 4.736 / 6.269 |
| Fronts-5 | 1152 | 1.220 / 5.140 / 6.287 / 7.558 | 1.196 / 5.197 / 6.405 / 8.162 |
| V3-Dual | 885 | 1.882 / 4.330 / 7.090 / 7.845 | 1.808 / 4.081 / 6.509 / 7.681 |
| V31-AI-A | 1728 | 0.256 / 2.065 / 3.317 / 4.372 | 0.256 / 2.043 / 3.379 / 5.311 |
| V31-AI-B | 1728 | 0.086 / 1.922 / 3.224 / 5.439 | 0.086 / 1.871 / 3.279 / 5.887 |
| Milan | 1140 | 1.560 / 4.627 / 6.312 / 8.486 | 1.441 / 4.081 / 5.913 / 6.954 |
| Breakthrough | 864 | 0.024 / 0.510 / 1.108 / 2.040 | 0.025 / 0.516 / 1.071 / 2.386 |

All 7,835 authority states matched. They include 6,050 states across
17 frontline cases and 1,785 in march and blocked movement cases,
including the 2k choke point. Frontline percentiles use nearest rank.
The 20k march computed 2,000 routes from 200 shared searches plus 300
local searches, with no fallback searches. All 2,000 members arrived.
The movement backlog fell from its 2,000 peak to zero at tick 200.
The V3.1 A case recorded 396 movement searches, 4,651 nodes, 33
projections and 148 offensive reviews. All four mass reporting workloads matched final authority,
intermediate traces and work. These transfer rosters add two physical
Corps HQs to the nominal size. The 20,002-unit case followed 200 active
Divisions over 280 ticks. Sixteen batch commands transferred 400 roots
in total. All 2,000 marching participants arrived. Movement backlog
and pending handoffs ended at zero. Median batch admission was
200.82 → 202.42 ms. Large reporting changes can cause a visible pause. The paired intelligence cases include the
unmodified 78-unit Free Play opening.

### Rendered Free Play and physical scale

Each case used a five-second warm-up and 600 frames at 1920 × 1080 in
micro view with the same camera, browser and running phases. There are
599 intervals between measured frames and 240 simulation ticks. The
synthetic physical rosters isolate the cost of displaying a large OOB.
They are separate from the active tactical simulation runs above.
The [paired results](evidence/tactical-formation-v12/paired.json) include
phase timings, private bytes, tick time, six open and closed battle views
at two widths and two UI scales, transfer results and point outcomes.

| Roster | V1.1 frame ms | V1.2 frame ms | Peak MiB | Peak backlog ticks |
| --- | --- | --- | --- | --- |
| Free Play · 78 | 4.970 / 6.606 / 8.568 / 11.310 | 4.464 / 5.207 / 5.799 / 7.279 | 652.5 → 653.1 | 0 → 0 |
| 1000 | 10.474 / 13.494 / 16.383 / 20.581 | 10.340 / 11.873 / 17.158 / 19.273 | 950.6 → 983.3 | 0 → 0 |
| 5000 | 34.985 / 44.966 / 57.835 / 72.553 | 34.322 / 40.166 / 47.063 / 64.041 | 1854.9 → 1852.8 | 0 → 0 |
| 10000 | 60.519 / 70.566 / 83.722 / 103.707 | 57.897 / 66.081 / 77.077 / 85.297 | 2961.5 → 2960.5 | 0 → 0 |
| 20000 | 109.307 / 135.837 / 149.875 / 159.071 | 107.011 / 126.393 / 133.213 / 148.693 | 4910.5 → 4906.2 | 0 → 0 |

| Roster | V1.1 running tick ms | V1.2 running tick ms | Discarded driver time in ns |
| --- | --- | --- | --- |
| Free Play · 78 | 0.013 / 0.104 / 0.158 / 1.977 | 0.009 / 0.091 / 0.122 / 1.929 | 0 → 0 |
| 1000 | 0.014 / 0.022 / 0.025 / 1.369 | 0.013 / 0.018 / 0.027 / 1.296 | 0 → 0 |
| 5000 | 0.016 / 0.026 / 0.038 / 5.388 | 0.015 / 0.021 / 0.032 / 5.340 | 0 → 0 |
| 10000 | 0.016 / 0.024 / 0.038 / 10.700 | 0.016 / 0.022 / 0.029 / 10.399 | 0 → 0 |
| 20000 | 0.015 / 0.023 / 0.040 / 22.581 | 0.016 / 0.023 / 0.035 / 21.445 | 0 → 0 |

Frame intervals measure CPU-side cadence, including waits. They are
not GPU timings. Every rendered roster matched its start and end authority
across builds. The fixed driver supplies 31.25 ms of virtual time per
frame, so zero backlog here cannot establish real-time throughput.
At 20k the median interval remained about 107 ms, roughly nine frames
per second. This is a display bottleneck despite the small tick cost.
The 1k case showed a larger p99 interval and a roughly 33 MiB higher
peak working set. Treat both timing and memory differences as observations
from one paired run. The initial 60-second cutoff truncated
the baseline at 544 frames. Its complete rerun and the candidate used
the longer bounded fixed-script timer.

### Ordinary Auto orders

The same 96 A/B point requests compared Regiments, Brigades and Divisions
on the installed terrain. Initial authority matched for all 96.
96 matched on first target contact, final disposition, elapsed
ticks, territory and HQ safety. Admission count, number moved, reason
and actual occupying IDs also matched for all cases. 12 had identical final authority
digests. New objective policy and scope records are intentional, even
where the physical outcome is unchanged. The original 60 successful
captures all remained secured, 22 orders waited, two were still capturing
and 12 were refused in preview. A secured claim required friendly control,
movement and an organised participant at the target.
