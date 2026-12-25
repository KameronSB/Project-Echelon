# Project Echelon · Specialised Battalion Roles V1 verification

**Windows x86-64 · Rust 1.98.0 · Bevy 0.20.0**

Development branch `Specialised-Battalion-Roles-V1` starts at verified
`main` commit `ae2519e5e5f69e58c046c89e7a290c6582cc61c1`. The last code
commit is `cced5b1`. The application used the installed V3 package and
isolated save and HUD directories. No terrain, hosted game data, engine
versions or dependencies changed.

[Eight exercises and screenshots](specialised-battalion-roles-v1.md) ·
[Commands](evidence/specialised-battalion-roles-v1/commands.md) ·
[Changed files](evidence/specialised-battalion-roles-v1/files.txt) ·
[Native observations and replay hashes](evidence/specialised-battalion-roles-v1/observations.txt)

## Transfer, staffing and authority

The first regression transferred Army 1's last Corps to Army 2. It
reproduced the fault with “Empty Army HQ still occupies a hex”. The
completed permanent handoff now checks the old parent. A released Corps
can in turn leave its Army and Army Group eligible. It does not scan for
unrelated empty commands. A command with children remains intact even
when none of its troops are ready.

Seven focused retirement tests passed. Coverage includes explicit
retention, owner-only release, future and timed attachments, pending
handoff and active front, cascading release, actual staff, national stock,
officer recall and save continuity. The independent Side B test checks
one credit, no repeated credit, identical subordinate IDs and rejection
of subsequent march and transport orders to the old HQ. A second review
caught retired attachments in presentation queries and stale off-map
movement during load. Both checks now reject those active references.
A retired command and its HQ keep historical IDs. Existing scenario
headquarters, shared HQs and Force roots are outside automatic retirement.

## Capabilities and replay

* [The catalogue](battalion-capabilities-v1.md) covers six stable types.
  Infantry preserves its old unit encoding, costs and combat values.
  Both countries drew replacements from finite national pools. Tests
  checked each personnel category, actual losses, combat demand, reserves,
  organisation, protection, terrain and the first combat pulse against
  estimates. A saved live battle stayed equal for the next 40 ticks.
* [Movement and observation](battalion-mobility-v1.md) tests cover mixed
  pace, queue replacement, friendly assembly, local screening, observation
  overlap and exclusions, confidence and mobile reserve choices. The
  distance limit does not expose private enemy reserves or create attack
  targets. National review replay preserved manual movement. Command
  summaries use effective on-map membership. A loan changes who counts
  a scout without changing the unit or its existing waypoints.
* The independent transport suite exercised both countries from Battalion
  through existing Army Group commands, including independent Regiments,
  Brigades, mixed Divisions and higher headquarters. It checked fronts,
  designated reserves, rejection, combat, capacity, redirection, expiry,
  queued onward movement, interruption and fresh-process replay.
  A 30-edge reference trip including a hill took 67 ticks by transport
  and 183 by march.
* The release worker read a **1,665,665-byte** infantry checkpoint made
  by the baseline at tick 24. It continued for 256 ticks with identical
  arrivals and final authority. Two 600-tick runs each of uncommanded,
  hold and capture-and-hold reproduced the baseline's complete per-tick
  authority digest files byte for byte. The V17 envelope is selected
  only for the new state. No old saves were overwritten.

## Windows renderer and pointer tests

The debug probes used real menu entries, pointer down/up events,
rendered controls and map picking. The observer checked live state.
Ticks are when the final checkpoint was sampled. They can be later
than the physical transition. The final eight role openings all passed.

| Lesson | Steps | Observed tick | Evidence |
| --- | ---: | ---: | --- |
| [Mobility](evidence/specialised-battalion-roles-v1/mobility.png) | 4/4 | 115 | U1002 led U1008, then shared its destination. The simulation measured 20 and 30 ticks from tick 80. |
| [Terrain](evidence/specialised-battalion-roles-v1/terrain.png) | 4/4 | 67 | U1003 led U1005. The simulation measured 29 and 64 ticks. |
| [Recon](evidence/specialised-battalion-roles-v1/recon.png) | 1/1 | 60 | Army report refreshed after the opening at tick 52. The original sample covered 32 cells including four extra cells. |
| [Armour](evidence/specialised-battalion-roles-v1/armour.png) | 3/3 | 158 | U1004 fought U2004 and occupied (1, 2) after control changed. |
| [Division](evidence/specialised-battalion-roles-v1/division.png) | 2/2 | 226 | All ten original assignments matched physical occupancy after a normal march. |
| [Loan](evidence/specialised-battalion-roles-v1/loan.png) | 3/3 | 0 | U1020 joined F110, then returned through dissolution while paused. |
| [Transport](evidence/specialised-battalion-roles-v1/transport.png) | 4/4 | 73 | All ten members finished reassembly at their assigned positions. |
| [Transfer](evidence/specialised-battalion-roles-v1/transfer.png) | 1/1 | 0 | F20050 and all 12 Battalions moved under F20051. F20049 and its physical HQ left active service. |

The initial march click hit a neighbouring HQ. Its exercise now uses an
unobstructed ground target at (−7, 8). The loan probe originally skipped
Preview dissolve. It now follows both actual controls. Review tightened
the march check to reject partial, appended, redirected and physically
mismatched outcomes. The race observer records the physical lead inside
a multi-tick frame. The normal clock and admission systems retain control.

### Strategic Redeployment regression

All eight previous guided exercises completed through their normal controls.

| Exercise | Observed stages | Tick |
| --- | ---: | ---: |
| March comparison | 6/6 | 112 |
| Division | 4/4 | 58 |
| Army | 4/4 | 63 |
| Frontline | 4/4 | 650 |
| Redirect | 5/5 | 91 |
| Interruption | 5/5 | 38 |
| Recovery | 6/6 | 53 |
| Battle group | 4/4 | 54 |

In ordinary manual Free Play the probe double-clicked the physical HQ,
used Redeploy and ordered a friendly move. Country A reassembled ten
members at tick 75 and held through 123. Country B reassembled ten at 48
and held through 96. Both released the hold through **Resume plan**.
Both wheel sweeps went from Tactical through Regiment, Division, Corps
and Regional and back with unchanged selection and authority. Northern
Italy V2 passed close, dense, breakdown, terrain-only and return checks
with idle caches and an empty command queue. The close and dense frames
were visually inspected.

**Desktop limitation.** On two fresh passive runs the Windows automation
client identified the game window but the window-state request returned
`unknown or expired node_repl continuation`. Both runs timed out at the
HQ prompt. No OS-level click or physical keyboard pass is claimed.
The native renderer logged the existing optional Vulkan overlay manifest
warning and the V3 warning for 66 unresolved candidate river sides. After
the second timeout, wgpu reported an invalid buffer and the render
thread panicked during teardown. The regular
rendered probes completed.

## What changed at 20,000 units

The [isolated countdown comparison](evidence/specialised-battalion-roles-v1/countdowns.md)
separates the cost of admitting movement from repeated strength updates
while a unit stays on the same edge. The change keeps the same published
changed-unit IDs and normal transition, reserve and readiness work.
It skips the extra strength reduction on a pure countdown. The 20,000-unit
follow-up used the same two isolated executables with 10,000 marching and
10,000 using transport. The table gives each timed repeat.

| Build | Active tick p50 / p95 / p99 / max (ms) | Active ticks/s | Peak working MiB |
| --- | --- | ---: | ---: |
| Diagnostics, 1 | 19.99 / 58.33 / 68.04 / 83.05 | 40.7 | 235.9 |
| Diagnostics, 2 | 24.31 / 65.95 / 79.57 / 84.63 | 34.2 | 235.9 |
| Countdown change, 1 | 15.49 / 55.02 / 67.87 / 68.48 | 49.8 | 236.7 |
| Countdown change, 2 | 16.22 / 53.52 / 61.63 / 70.83 | 51.5 | 236.7 |

All four delivered 280 ticks with every member home by tick 190.
The same 23,000 admission searches visited 6,726,000 nodes, with zero
execution searches. Child summaries stayed at 1,127,400. Unit summary
visits fell **65.03%**, from 2,484,670 to 868,840. Both builds ended with
the same digest, `fe200db1d183…`. Other builds ran during parts of this
comparison. Work counts and final equality are the reproducible results.

### Six-role simulation

[All 20 cases, distributions and route work](evidence/specialised-battalion-roles-v1/headless.md)
and [worker outputs including memory](evidence/specialised-battalion-roles-v1/movement.json)
cover 1,000, 5,000, 10,000 and 20,000 physical units. Each case performed
an untimed reference plus two measured release trials with exact final
state and work checks. Each delivered 280 ticks. These timings exclude
command admission and the renderer.

| 20,000-unit case | Active tick p50 / p95 / p99 / max (ms) | Active ticks/s | Peak working MiB | Result |
| --- | --- | ---: | ---: | --- |
| Mass transport | 41.55 / 87.07 / 96.68 / 96.68 | 23.0 | 243.6 | 20,000 arrivals |
| Half marching | 12.16 / 45.34 / 53.43 / 60.25 | 61.0 | 239.9 | 20,000 arrivals |
| March | 4.37 / 82.99 / 106.24 / 111.41 | 56.9 | 236.4 | 20,000 arrivals |
| Combat | 0.04 / 21.69 / 28.07 / 47.90 | 322.5 | 71.6 | 1,000 completed combats |
| Loans | 0.0008 / 56.45 / 67.47 / 67.47 | 99.3 | 94.8 | 24 returns in eight expiry ticks |

The table uses the larger value of each latency statistic and lower
throughput across repeats. Loan medians include waiting. The eight
grants took up to 97.83 ms each and expiry ticks took up to 67.47 ms.
These structural changes still have visible costs.

The matrix preceded the last composition and observer fixes. A repeat
of the 20,000-unit mixed case on the final simulation during compilation
gave **19.85 / 58.12 / 74.73 / 93.85 ms**, 42.1 active ticks/s and
241.2 MiB. Both sets had identical outcomes and digest
`0b788d48ebb7…`. Both visited 837,322 unit summaries and 7,361,893 route
nodes in 23,000 admission searches. All 20,000 arrived by tick 195.
No tick-time path searches were needed in these unobstructed routes.
The timing spread rules out a fixed speedup or tick-rate guarantee.

## Release rendering

The [per-phase results](evidence/specialised-battalion-roles-v1/native.json)
include frame and tick percentiles, memory, admission, zoom, counter work
and initial and final state digests. Each release capture used the synthetic
scale roster at 1920 × 1080, AutoNoVsync and 900 frames. The script
moves through fixed views, pan, OOB interaction, running time, selection,
a 72-frame wheel sweep, movement, four-unit stacks and combat. It requests
one tick on each of 368 specific frames. Each run delivered exactly those
ticks with zero backlog or discarded time. This measures scripted frame
delivery. The rate of a live game clock under prolonged load can differ.

### Mixed types and strategic movement

Each roster used all six types, with the roles and transport flags checked
in the start and finish records. The script sent 48% of physical units by
transport and 48.5% by ordinary orders. The remaining units staged contact.
At 20,000, that is **19,300 separate requests** including 9,600 transports,
4,800 four-unit stacks at the checkpoint and 100 admitted battles.
Movement, wheel and combat are separate windows. The combat window
includes the time after a battle resolves. The movement window includes
arrival. Admission is separate. Peak working memory is sampled across
the capture. Short active windows can put p95 and p99 on the maximum.

| Units | Moving FPS | Moving frame p50 / p95 / p99 / max (ms) | Wheel FPS | Combat FPS | Admission ms | Peak MiB |
| ---: | ---: | --- | ---: | ---: | ---: | ---: |
| 1,000 | 95.6 | 8.35 / 23.85 / 23.85 / 23.85 | 159.2 | 163.2 | 26.7 | 816.3 |
| 5,000 | 37.4 | 24.40 / 44.08 / 44.08 / 44.08 | 75.4 | 88.5 | 111.7 | 892.7 |
| 10,000 | 21.5 | 39.01 / 80.34 / 80.34 / 80.34 | 53.1 | 67.7 | 202.5 | 984.1 |
| 20,000 | 11.9 | 81.35 / 164.27 / 164.27 / 164.27 | 47.8 | 39.1 | 404.0 | 1,120.3 |

**The 20,000-unit burst still stalls.** The 18 active movement intervals
had a median simulation tick of 12.08 ms and median main-world schedule
of 77.94 ms. Median PostUpdate was 34.57 ms. These are separate
distributions. They do not add up to a frame breakdown. The mixed-type
series recorded 140,600 macro source visits during movement, compared
with 76,300 in the candidate's infantry transport trial. It also recorded
190,064 micro visits compared with 215,400. The mix changes when units
move and which counters update. This makes the different role workloads
unsuitable for a direct before-and-after claim.

The wheel sweep itself recorded zero micro and macro source visits.
At 20,000 units the six-role sweep wrote 66 counter images and cloned
11,481,856 bytes compared with 29 writes and 5,075,712 bytes for infantry.
Combat frame p95 reached 75.54 ms. Batching the extreme admission burst
and reducing the cost of changed counter and macro updates remain open
performance work.

### Same infantry roster before and after

Each pair used the same camera sweep, input, movement counts and tick
sequence, with equal starting and ending authority. This comparison
uses the existing Presentation V2 workload. The mixed-type series above
has its own timing and digests. Each cell shows baseline → candidate FPS
for the same roster. March rows use the median of two runs per build,
including a reverse-order pair. The split row uses one run per build. The first four columns include stationary,
pan, OOB and running phases at that camera setting.

| Units and orders | Strategic | Operational | Tactical | Crowded | Wheel | Moving | Combat |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 march | 204.8 → 214.4 | 212.7 → 215.1 | 188.3 → 213.0 | 211.2 → 214.8 | 148.8 → 158.1 | 142.1 → 133.6 | 186.4 → 195.5 |
| 5,000 march | 208.3 → 186.5 | 146.1 → 138.8 | 163.1 → 157.8 | 160.4 → 148.2 | 86.1 → 76.7 | 43.3 → 54.4 | 162.1 → 141.7 |
| 10,000 march | 184.5 → 170.6 | 131.5 → 127.5 | 176.4 → 163.1 | 149.7 → 134.3 | 57.3 → 59.0 | 31.9 → 36.4 | 133.7 → 130.0 |
| 20,000 march | 143.9 → 132.4 | 114.8 → 117.4 | 143.5 → 155.9 | 108.8 → 116.3 | 47.8 → 47.9 | 17.5 → 20.4 | 96.1 → 106.2 |
| 20,000 split | 120.3 → 150.7 | 122.6 → 123.8 | 148.8 → 156.3 | 107.8 → 118.0 | 49.9 → 48.2 | 15.2 → 14.6 | 44.2 → 46.1 |

The same-roster 20,000-unit ordinary march used 188,600 micro visits
and 33,900 macro visits in both builds. Its median simulation tick in
the first pair fell from 11.87 to 2.61 ms. In reverse order the
corresponding values were 9.96 and 3.10 ms. Ordinary movement throughput
improved at this size while strategic-view FPS declined. The 20,000-unit
split trial still took 409.9 ms to admit, against 398.3 ms on the
baseline. It recorded 14.6 moving FPS against 15.2. There is no uniform
frame-rate improvement. The retained presentation work counts and the
unchanged authority traces are more reliable than small FPS differences.

In the [native data](evidence/specialised-battalion-roles-v1/native.json),
`old` and `after` are the first infantry pair. `reference` and
`reversed` are the reverse-order pair. `before` and `aftermix` are the
split infantry pair. `typed` is the mixed-role series.

## Verification scope and limitations

| Check | Result |
| --- | --- |
| Workspace formatting and included Rust files | Clean detached checkout passed `cargo fmt` and direct `rustfmt` on 41 included files |
| Workspace check and strict Clippy | Passed with all targets and all features for Clippy |
| Workspace tests | Passed. App 926, core 70, map tool 2 and simulation library 1,008, plus integration tests and child workers |
| App filters | Macro 40 passed. Overview 31 passed and one opt-in. Guided and transport filter 18 passed |
| App opt-in suite | 34 passed, including the deferred overview and the V3 mixed march test |
| Non-app release opt-ins | Passed, including historical Free Play and tactical checkpoints. The log reports 149 passes across test binaries and child processes. The separate transport suite passed 14 cases plus its child workers. The corridor probe passed. |
| Offline map tool | Printed usage and exited successfully. No generation performed |
| Native launch | Debug and release executables built and ran. The release build printed 31 unused-code/import warnings for conditional app paths |

The [command record](evidence/specialised-battalion-roles-v1/commands.md)
lists explicit opt-in exclusions. The original working copy contained an
unrelated trailing-space edit in `crates/ech_app/src/presentation_probe.rs`.
It remains unstaged and outside this branch's commits. That file can still
cause a formatting difference in the local checkout.

Values are provisional and compiled into the immutable catalogue.
The ordinary sandbox keeps its existing forces. There is no equipment
economy, rail inventory, new combat arm, fog-of-war system or independent
scouting AI. The [extension notes](battalion-capabilities-v1.md) describe
the remaining work for artillery, engineers, anti-tank and anti-air units.
The installed V3 files remain necessary to run the eight exercises.

## Contributors

All four specialists ran with the requested `gpt-6.3-astra` model and
High reasoning effort. No fallback or nested delegation was used.
Parallel read-only audits preceded agreed interfaces and isolated
detached worktrees. The lead reviewed and integrated the commits.

| Contributor | Work |
| --- | --- |
| A | Capability catalogue, personnel and combat integration, supply, typed scale fixture and cross-review of command retirement |
| B | Mixed movement, route pricing, redeployment, bounded reconnaissance, reserve choices and independent guide review |
| C | Unit symbols, hover and inspector details, mixed counts, retirement and retention UI, selection cleanup and transfer control lookup |
| D | Independent country, casualty and replay tests, movement instrumentation, countdown optimisation, benchmark fixtures and evidence audit |
| Lead | Reproduction, lifecycle and conservation rules, V17 and composition cache, mixed Free Play openings, guides, observer corrections, integration, final suites, native checks and publication |
