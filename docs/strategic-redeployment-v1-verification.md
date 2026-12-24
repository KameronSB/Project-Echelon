# Project Echelon · Strategic Redeployment V1 verification

**24 December 2026 · Windows · Rust 1.98.0 · Bevy 0.20.0**

The starting point was the clean, remote-verified `main` at
`e779fc1e01705cb951b206274674f7f5a7ca58be`. Work is on
`Strategic-Redeployment-V1`. The installed Northern Italy V3 package was
read in place. No terrain, save fixtures, dependencies or engine versions
were changed.

[Controls, exercises and screenshots](strategic-redeployment-v1.md) ·
[Commands](evidence/strategic-redeployment-v1/commands.md) ·
[Changed files](evidence/strategic-redeployment-v1/files.txt) ·
[Observed receipts, positions and replay digests](evidence/strategic-redeployment-v1/observations.txt)

## Gameplay acceptance

The ordinary manual Free Play probe starts with zero fronts, no active
review and no opponent. It double-clicks the physical HQ, clicks Redeploy,
right-clicks terrain, checks the ten accepted IDs with unchanged starting
positions, runs the clock and checks every assigned destination in
occupancy. After 48 more ticks under manual control it clicks Resume plan
and checks that all ten holds were released.

| Side | Command and target | Reassembled | Held through | Released |
| --- | --- | ---: | ---: | --- |
| A | F110 at (−13, 7) | 75 | 123 | Yes |
| B | F210 at (13, −7) | 48 | 96 | Yes |

The native menu smoke runs start from the review catalogue. Each uses the
rendered controls and actual map picking. The guide requires a fresh
non-queued redeployment receipt for the expected selection and target,
observes physical progress and checks its particular outcome. Skipping a
step does not mark it observed. The probe compares the original frontline
IDs on completion. The tick column records when the probe observed the
last checkpoint, which can be a few frames after the transition.

| Review | Observed steps | Accepted IDs | Tick | Evidence |
| --- | ---: | ---: | ---: | --- |
| [March versus redeploy](evidence/strategic-redeployment-v1/compare.png) | 6/6 | 1 | 112 | U1002 finished before U1008, then both occupied the same cell |
| [Division](evidence/strategic-redeployment-v1/division.png) | 4/4 | 10 | 58 | HQ and nine Battalions assembled and held |
| [Army](evidence/strategic-redeployment-v1/army.png) | 4/4 | 32 | 63 | The Army and both Corps reached their assigned cells |
| [Frontline](evidence/strategic-redeployment-v1/front.png) | 4/4 | 10 | 651 | Existing Corps parent and line survived the override in a staged session |
| [Redirect](evidence/strategic-redeployment-v1/redirect.png) | 5/5 | 10 | 92 | A second accepted order replaced a moving column |
| [Interruption](evidence/strategic-redeployment-v1/interrupt.png) | 5/5 | 1 | 39 | U2004 captured the destination, U1002 halted on the friendly side |
| [Recovery](evidence/strategic-redeployment-v1/recover.png) | 6/6 | 1 | 54 | Organisation rose above the arrival value |
| [Battle group](evidence/strategic-redeployment-v1/group.png) | 4/4 | 11 | 54 | U1020 retained its loan, assignment sequence and original parent |

The first comparison exposed a neighbouring HQ that intercepted a
[destination click](evidence/strategic-redeployment-v1/target.png).
Direct transport gestures now pick the underlying hex. Unit selection,
ordinary right-click and Ctrl-right assignment still use the usual rules.
[The replacement receipt and cyan routes](evidence/strategic-redeployment-v1/route.png)
show the corrected interaction. At high density artwork can still cover
individual route segments. Zoom or move the camera to inspect them.

Both builds passed the native wheel sweep through Tactical, Regiment,
Division, Corps and Regional in both directions for A and B. Selection
and simulation authority survived. Stack access, named HQ selection,
Parent, the guided rectangle and a direct attack passed. The manual
frontline attack and the shared-HQ attack retained their targets through
ticks 134 and 132 respectively, matching the baseline. The V2 overview
probe passed close, dense, breakdown, terrain-only, cache and return
checks with no command or state changes. Close and dense frames were
inspected. Native runs enabled the help audit.

**Desktop limitation.** These are real Windows renderer runs using Bevy
pointer edges. The independent Windows automation client located the
window, but attempts to read its desktop surface expired or lost the
short-lived window. A passive launch ended before a verified OS gesture.
No manual desktop click or physical keyboard pass is claimed. The existing
V3 river warning about 66 unresolved candidate sides and the missing
optional Vulkan overlay manifest appeared during native launches. Neither
prevented rendering.

## Authority, save and regression checks

* The independent release suite passed nine cases and a child process
  replay. Both countries exercised a single Battalion, organic and
  independent commands, Regiment, Brigade, Division, Corps, Army and
  existing Army Group hierarchy. Current beneficiaries of a loan moved
  with the host. Removed and expired loans retained their accepted orders.
  A later attachment did not join. An active front, designated reserve and
  offensive plan respected manual ownership through handback.
* A 30-edge trip including a hill took **67 ticks by transport and 183
  by march**. Tests cover lower initial ORG, stationary recovery, full
  contact delay, queueing an attack behind reassembly, interrupted queues,
  invalid replacements, capacity retries, cancellation and redirection.
  Mixed-side orders, engaged recipients, forged phases and orphaned
  queued routes were rejected. The 480-member comparison reproduced the
  existing march routes.
* The candidate read a 1,665,665-byte checkpoint created at tick 24 on
  the base. It reproduced 256 continuation ticks, arrival digest and final
  authority. All three V3 authority traces matched the base byte for byte
  over 600 ticks with two repetitions each. These cover uncommanded play,
  hold, and capture-and-hold. Existing V1 and tactical historical fixtures
  also ran in the opt-in suite. V16 is emitted for retained transport or
  non-default rules. Ordinary saves keep their previous version selection.
* Formatting, direct rustfmt on 41 included Rust files, workspace checking
  and strict Clippy passed. The standard workspace recorded **2,007 passed,
  163 ignored**. The explicit opt-in commands passed 32 application tests
  and 113 non-app tests plus their child invocations. Focused runs passed
  40 macro, 31 overview, 17 redeployment/guide, 16 player-order and 68
  selection and presentation checks, against 67 in the baseline filter.
  The tactical authority parent and its workers, three analysis-script
  tests and the mapgen usage check passed. Filtered counts overlap.
* Two earlier full-suite runs caught the compact formation row exceeding
  its 500-pixel fallback and a stale invalid-version test that used 16.
  The row now includes the additional icon and gap. Version 17 exercises
  rejection. Both tests passed on the final run. The release build retained
  the baseline's 31 unused-import and dead-code warnings. The required
  development-profile Clippy run had no warnings.

## Routing and fixed ticks

The planner shares a reverse, cost-aware friendly microhex field per
compatible approach with local trees reused at its gateways. Participant
snapshots bound the hierarchy walk and the existing index supplies inbound
reservations. The shared search is bounded by the loaded map. A separate
local budget scales with the group. Individual long-distance fallback is
disabled. A cheaper settled predecessor can avoid redundant edge pricing.
The ordinary active movement index drives travel. Held units have no
transport polling loop, and guide or counter reads never plan a route.

A 144-hex synthetic comparison used five origins. The table shows settled
nodes. Parent construction and masking were outside the timed section.

| Terrain | Full search | Centre-line parents | One-ring buffer | Result |
| --- | ---: | ---: | ---: | --- |
| Plain | 1,015 | 827 | 1,015 | Same paths, medians 756 / 617 / 739 µs |
| Ridge | 5,982 | 1,127 | 2,665 | Both masks changed paths |
| Distant gap | 5,463 | 697 | 2,138 | Both masks lost all five reachable routes |

The small plain saving did not justify changing reachability. Production
retains the exact microhex domain. This experiment used synthetic parents
only. No imported territory was repartitioned.

[Baseline formation movement](evidence/strategic-redeployment-v1/baseline-movement.csv)
uses the prior preview and admission benchmark. Its 1,000 active members
cleared in 200 ticks, or 222 at the choke. At larger totals that older
fixture caps active members at 2,000. Use the new direct march below for
the full-roster comparison.

[Full movement data](evidence/strategic-redeployment-v1/movement.csv)
includes active and all-tick p50/p95/p99/max, per-Division admission,
route work, active throughput, control-loss cost and whole-process peak
working set. Each release worker ran one checked physical trial and one
timed trial and compared complete final authority and work. These are
single-machine samples. Tick time excludes admission and the explicit
closure. The timed 280 ticks include idle time after arrival. Active
percentiles use only ticks starting with a nonempty movement index.
The first pass overlapped builds. The table uses a separate serial run.

| Workload | Units | Last active tick | Active tick p50 / p95 / p99 / max ms | Active ticks/s | Peak MiB | Admission nodes / searches | Ending active |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: |
| Mass | 1,000 | 75 | 1.41 / 2.64 / 2.72 / 2.72 | 689.9 | 17.9 | 34,600 / 250 | 0 |
| Mass | 5,000 | 75 | 8.12 / 14.94 / 15.64 / 15.64 | 121.6 | 64.8 | 173,000 / 1,250 | 0 |
| Mass | 10,000 | 75 | 19.12 / 35.80 / 43.45 / 43.45 | 50.4 | 123.7 | 346,000 / 2,500 | 0 |
| Mass | 20,000 | 75 | 44.29 / 75.05 / 76.86 / 76.86 | 22.9 | 239.2 | 692,000 / 5,000 | 0 |
| Mixed | 1,000 | 190 | 0.52 / 1.57 / 1.88 / 1.97 | 1,519.0 | 17.7 | 336,300 / 1,150 | 0 |
| Mixed | 5,000 | 190 | 3.01 / 8.97 / 11.02 / 11.17 | 270.6 | 64.3 | 1,681,500 / 5,750 | 0 |
| Mixed | 10,000 | 190 | 6.63 / 20.50 / 24.61 / 24.69 | 120.0 | 121.5 | 3,363,000 / 11,500 | 0 |
| Mixed | 20,000 | 190 | 15.55 / 48.21 / 59.98 / 60.04 | 51.2 | 235.4 | 6,726,000 / 23,000 | 0 |
| Choke | 1,000 | 84 | 1.53 / 2.63 / 2.70 / 2.70 | 689.2 | 16.1 | 40,650 / 200 | 0 |
| Choke | 5,000 | 84 | 8.63 / 14.46 / 15.15 / 15.15 | 122.5 | 59.4 | 203,250 / 1,000 | 0 |
| Choke | 10,000 | 84 | 18.89 / 31.09 / 33.15 / 33.15 | 54.6 | 112.7 | 406,500 / 2,000 | 0 |
| Choke | 20,000 | 84 | 44.83 / 74.52 / 76.19 / 76.19 | 23.3 | 217.9 | 813,000 / 4,000 | 0 |
| Interrupted | 1,000 | 280 | 0.50 / 1.16 / 2.61 / 2.75 | 1,596.7 | 16.4 | 40,650 / 200 | 800 |
| Interrupted | 5,000 | 280 | 2.82 / 6.52 / 14.90 / 15.69 | 282.4 | 61.1 | 203,250 / 1,000 | 4,000 |
| Interrupted | 10,000 | 280 | 5.86 / 16.74 / 33.22 / 37.15 | 132.2 | 114.5 | 406,500 / 2,000 | 8,000 |
| Interrupted | 20,000 | 280 | 13.19 / 39.42 / 75.66 / 80.28 | 57.4 | 221.5 | 813,000 / 4,000 | 16,000 |
| March | 1,000 | 190 | 0.37 / 2.11 / 2.22 / 2.26 | 1,616.5 | 17.6 | 646,750 / 2,000 | 0 |
| March | 5,000 | 190 | 2.07 / 12.33 / 13.53 / 13.61 | 280.4 | 62.7 | 3,233,750 / 10,000 | 0 |
| March | 10,000 | 190 | 4.30 / 26.91 / 29.44 / 29.76 | 130.3 | 119.3 | 6,467,500 / 20,000 | 0 |
| March | 20,000 | 190 | 10.81 / 61.04 / 65.75 / 70.31 | 55.7 | 231.3 | 12,935,000 / 40,000 | 0 |

Mass and choke redeploy all members. Mixed alternates pairs of Divisions
between march and transport. March sends everyone through the normal
player order. All four delivered every member with zero remaining orders.
In the interruption trials both passage cells were transferred to the
opposing side after tick 10. One fifth of the roster halted before the
lost cells. The other four fifths remained in capacity queues behind them
at tick 280. Nobody crossed. Waiting orders are live work, distinct from
clock backlog. Every case delivered 280 ticks with no en-route route
searches. The cap of 512 recipients applies per command. The 20,000-unit
case issues 2,000 Division commands.

## Native frames and workload limits

[Phase distributions](evidence/strategic-redeployment-v1/native.csv)
and [process peaks, admissions and hashes](evidence/strategic-redeployment-v1/native-runs.csv)
cover the Windows release executable at 1920 × 1080, AutoNoVsync on
24 logical processors (AMD64 family 25, model 33). Each capture contains
900 frames, 368 delivered ticks, zero discarded time and zero peak clock
backlog. FPS uses measured frame intervals. Simulation time is scripted.
The results measure frame throughput on this machine, without a guarantee
of a particular real-time speed.

In the paired Presentation V2 workload the same builds ran twice in
opposite orders. Both matched the base authority digests, clock inputs,
camera sweep, selection, forced crowded face count, activity and stacks.
These are medians of the two FPS measurements, main → final.

| Physical units | Regional | Tactical | Forced crowded | Selection | Wheel | Active movement | Dense | Combat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 300 → 236 | 254 → 215 | 277 → 227 | 191 → 176 | 148 → 153 | 130 → 140 | 250 → 227 | 248 → 187 |
| 5,000 | 238 → 234 | 212 → 198 | 198 → 196 | 176 → 179 | 91 → 87 | 58 → 57 | 198 → 190 | 183 → 176 |
| 10,000 | 210 → 196 | 185 → 200 | 152 → 152 | 153 → 156 | 61 → 62 | 35 → 35 | 161 → 159 | 149 → 145 |
| 20,000 | 163 → 159 | 171 → 161 | 119 → 105 | 141 → 124 | 51 → 49 | 21 → 20 | 129 → 141 | 113 → 114 |

The busiest forced view draws 8,494 faces on both builds. The 20,000-unit
selection and forced crowded results fell around 12%. The largest
relative drops were in the 1,000-unit run. Its regional median frame
increased from about 3.2 to 4.1 ms. Those phases showed zero micro and
macro source visits, and the same final executable ran at 287 regional FPS
in the mixed trial before movement began. This variability limits causal
claims. The 20,000-unit ordinary active movement maxima reached 230 ms.
Do not infer uniformly smooth play from the median.

A separate mixed run orders 96.5% of the roster with individual short
orders. 48% of all units use transport and 48.5% march. After arrival,
the script checks four-unit stacks and admits live border combats.
This is a stress test of many independent requests, different from the
shared Division approaches in the headless cases. The phases are
sequential. Movement and combat rates below refer to their own windows.

| Units | Active movement FPS | Frame p50 / p95 / p99 / max ms during movement | Wheel FPS | Stacks | Battles | Combat FPS | Peak working MiB | Movement admission ms |
| ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 119.9 | 7.03 / 13.16 / 13.16 / 13.16 | 176.1 | 240 | 5 | 211.6 | 829 | 26.4 |
| 5,000 | 38.9 | 19.72 / 49.07 / 49.07 / 49.07 | 90.3 | 1,200 | 25 | 115.6 | 910 | 106.1 |
| 10,000 | 27.5 | 27.78 / 75.39 / 75.39 / 75.39 | 63.7 | 2,400 | 50 | 89.0 | 1,000 | 197.9 |
| 20,000 | 15.9 | 47.07 / 145.68 / 145.68 / 145.68 | 53.6 | 4,800 | 100 | 56.9 | 1,133 | 394.9 |

Admission is measured separately from the frame intervals. The extreme
19,300-order burst still takes about 395 ms. Mixed combat p95 reached
47.67 ms at 20,000. The mixed trial included more changed-counter work
during recovery, with 160,800 micro visits in combat versus 23,200 in
the ordinary case. Short windows can place p95 and p99 on the maximum.
These are remaining performance limits.

The data includes the initial widely separated runs and partial first
mixed series. The 5,000-unit mixed launch exited without a timing file.
A fresh series completed all four rosters. During rematching the first
1,000-unit reference lost a wheel step at frame 692. It and its candidate
are labelled `mismatched-*` and excluded from the paired medians. A fresh
pair and reverse order repeat passed the unchanged comparator. No initial
or mismatched runs contribute to the reported paired medians.

## Division of work

Four specialists ran with the requested `gpt-6.3-astra` model and High
reasoning effort. No model fallback or nested delegation was used.
The first reviews were read-only. Implementation proceeded in separate
detached worktrees with agreed command, status and receipt contracts.

| Contributor | Responsibility |
| --- | --- |
| A · Authority | Command admission, phases, timing, ownership, queue transitions, combat and V16 validation |
| B · Routing | Effective assembly hierarchy, shared microhex searches, reservation limits, predecessor pricing and macro corridor experiment |
| C · Presentation | Toolbar and shortcut, receipts, route mesh, markers, wider summaries and independent native capture review |
| D · Verification | Independent cross-country integration tests, fresh-process save replay, physical reference and full-roster performance harness |
| Lead | Baseline and integration review, guided openings and observers, terrain picking fix, native ordinary and mixed probes, suite corrections, final measurements and branch publication |
