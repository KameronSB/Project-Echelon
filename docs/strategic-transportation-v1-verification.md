# Project Echelon · Strategic Transportation V1 verification

Branch `Strategic-Transportation-V1` starts at `e779fc1e01705cb951b206274674f7f5a7ca58be`.
The [controls and simulation contract](strategic-transportation-v1.md)
and [source audit](railway-fixture-v1.md) describe the delivered scope.

## What was exercised

- Two real Free Play orders sent Country A's 1st Division to South Fields
  and cancelled a pending departure respectively. All ten members were
  admitted in each lesson. The travelling lesson observed a passenger
  off the map at tick 18 and all ten members holding on the map at tick 83.
  The cancellation lesson stayed paused. Neither created a front.
- On installed V3, both sides admitted an independent Battalion and
  completed trips with a reporting Battalion, Regiment, Brigade,
  Division, Corps, Army and Army Group. The largest tested commands
  included 23 physical members.
  Additional tests covered a Division with defensive duties, renewed plan
  participation, transferred members, loan expiry in a battle group,
  loss before departure, hostile or absent destinations, mixed admission,
  redirection at a junction, cancellation, blocked landing and shared leases.
- Passenger tests checked physical occupancy, contact, engagement and
  movement indexes, readiness, personnel, stock, officer containers and
  operational membership. Restricted orders could not move, fight with
  or resume a passenger. Both directions of segment 200 required control
  along the entire path. A control reversal held a loaded train until
  the line became friendly again.
- A writer saved during a two-sided service interruption. Two fresh
  readers independently matched 128 continuation ticks. The test also
  checked physical arrival and retained holds. Historical Free Play,
  active tactical captures and earlier policy checkpoints replayed.
  V3 and V2 data packages were neither rewritten nor regenerated.
- Baseline and candidate Windows runs traversed all five Auto tiers and
  back on both sides. Stacks, Parent, help registration, selection of
  1002/1003/1008 by rectangle, assigned A and stacked B manual attacks,
  capture and hold were observed. The V2 close, regional, breakdown,
  terrain-only and restored views kept authority unchanged. The raw
  coalesced Windows press/release test also passed. These were instrumented
  native windows with scripted pointer, wheel and keyboard events through
  production input handlers. No hand-operated desktop or physical mouse
  test is claimed.

| Native capture | Observation |
| --- | --- |
| [Station](evidence/strategic-transportation-v1/station.png) | Hover reports 0/3 platforms in use at South Fields |
| [Admission](evidence/strategic-transportation-v1/admission.png) | Real right-click, selected roster and station route |
| [Travel](evidence/strategic-transportation-v1/transit.png) | Marching, queue, passengers and track overlay |
| [Arrival](evidence/strategic-transportation-v1/arrival.png) | Ten holding, five guide steps observed |
| [Cancellation](evidence/strategic-transportation-v1/stopped.png) | Ten stopped at tick zero |

## Verification record

Formatting, 41 directly included Rust files, all-target checking and
strict all-feature Clippy passed under Rust 1.98.0. The workspace passed
2,004 tests. The separate runs passed 33 opt-in app and 139 release
non-app tests. Focused runs included 17 rail-filtered simulation tests,
three rail process tests, nine rail-filtered app tests, 40 macro,
30 overview, ten guided, 16 manual order tests and both countries'
fresh-process tactical replays. Counts overlap. Eight Python analysis
tests passed. The offline map tool printed usage without writing assets.
The optimized app build emitted 31 existing unused probe warnings. The
required development-profile strict Clippy command passed. The first
opt-in run exposed a historical menu comparison counting the two new
lessons. Excluding only those keys restored the fixed 54-row reference.
All 33 app opt-ins passed on rerun.

[Exact commands](evidence/strategic-transportation-v1/commands.md) ·
[Test and input excerpts](evidence/strategic-transportation-v1/acceptance.txt) ·
[Changed files](evidence/strategic-transportation-v1/files.txt) ·
[Raw profiles and summaries](evidence/strategic-transportation-v1/profiles.zip)

## Rail workload

A synthetic roster used parallel bidirectional lines. Each row had
100 physical units per side. Eight ten-member Divisions on each side
travelled in opposing directions, sharing capacity three across the
central segment. One contact per row ran concurrently. Both clear and
interrupted headless cases used 240 idle ticks followed by 128 active
ticks. The interruption closed a central segment per side in every
fourth row after 20 active ticks and reopened it after 56. Each process
continued without new orders for up to 2,000 extra ticks to measure
clearance. All 16 headless runs reached zero residual passengers. The
queue includes deferred assembly starts. Counts below were identical
across the two runs. Paired columns give clear then interrupted values.

| Units | Sent | Searches / hits | Peak queued | Peak aboard | Battles | Arrived at 128 | Extra ticks to clear |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1000 | 800 | 80 / 720 | 608 | 417 | 5 | 10 / 6 | 539 / 563 |
| 5000 | 4000 | 400 / 3600 | 3808 | 1987 | 25 | 50 / 36 | 595 / 660 |
| 10000 | 8000 | 800 / 7200 | 7808 | 3880 | 50 | 65 / 48 | 658 / 666 |
| 20000 | 16000 | 1600 / 14400 | 15808 | 7494 | 100 | 65 / 48 | 658 / 666 |

At 20k the interrupted run still had 15,952 active passengers after
128 ticks. The last arrival was at active tick 794. High admission rates
therefore do not imply instant movement. Search counts stayed flat
after dispatch. At most 1,600 rail searches settled 10,400 nodes for
16,000 passengers. The busiest timetable had 6,400 subordinate batches.

### Headless results

All distributions below give p50 / p95 / p99 / max in milliseconds.
Headless memory is the process peak working set for the interrupted
trial, including the final drain. Admission is timed separately from
the ticks. The [full table](evidence/strategic-transportation-v1/headless.csv)
also contains private memory, work and queue counts for every trial.

| Units | Run | Clear tick | Interrupted tick | Interrupted admission ms | Peak MiB |
| ---: | ---: | --- | --- | ---: | ---: |
| 1000 | 1 | 0.49 / 0.75 / 0.94 / 0.96 | 0.47 / 0.74 / 0.95 / 0.96 | 2.74 | 9.7 |
| 1000 | 2 | 0.48 / 0.75 / 0.97 / 0.98 | 0.48 / 0.76 / 0.97 / 0.99 | 2.87 | 9.7 |
| 5000 | 1 | 2.91 / 3.87 / 4.89 / 5.11 | 2.91 / 3.74 / 3.93 / 3.94 | 17.33 | 23.7 |
| 5000 | 2 | 2.92 / 3.85 / 4.13 / 4.38 | 3.08 / 4.44 / 5.71 / 5.86 | 18.17 | 23.7 |
| 10000 | 1 | 6.53 / 8.14 / 9.25 / 9.63 | 6.34 / 8.01 / 9.12 / 9.20 | 37.16 | 40.7 |
| 10000 | 2 | 6.96 / 9.31 / 10.05 / 10.43 | 7.57 / 9.93 / 11.25 / 11.32 | 41.38 | 40.8 |
| 20000 | 1 | 13.28 / 17.69 / 18.36 / 18.75 | 13.04 / 17.17 / 18.55 / 18.71 | 79.99 | 74.0 |
| 20000 | 2 | 13.22 / 16.89 / 18.07 / 18.08 | 13.73 / 17.48 / 18.56 / 19.06 | 80.30 | 74.0 |

### Rendered interruption

The release script ran at 1920 × 1080, scale 1 and AutoNoVsync. Each
process delivered exactly 368 scripted ticks in 900 frames. Its initial
and final authoritative digests matched the corresponding headless
trace. All 128 active frames matched combat counts, ground movement
counts and the fixed clock, with no backlog or discarded time. Frame
intervals exclude the cross-phase sample and setup at frame 719.
Memory is the sampled peak working set during the active window.
[Native measurements](evidence/strategic-transportation-v1/native.csv)

| Units | Run | FPS | Frame ms | Sim tick ms | MiB | Active ticks |
| ---: | ---: | ---: | --- | --- | ---: | ---: |
| 1000 | 1 | 181.0 | 5.29 / 7.41 / 8.44 / 8.55 | 0.65 / 0.93 / 1.21 / 1.25 | 805.2 | 128 |
| 1000 | 2 | 165.0 | 5.64 / 8.50 / 9.35 / 9.83 | 0.65 / 1.04 / 1.31 / 1.35 | 830.6 | 128 |
| 5000 | 1 | 69.6 | 12.81 / 21.36 / 24.04 / 24.12 | 3.70 / 4.70 / 5.23 / 5.27 | 882 | 128 |
| 5000 | 2 | 61.5 | 14.80 / 24.28 / 27.92 / 28.60 | 4.02 / 5.29 / 6.46 / 6.56 | 884.6 | 128 |
| 10000 | 1 | 43.4 | 20.77 / 31.50 / 32.35 / 33.35 | 7.69 / 9.69 / 10.90 / 10.98 | 966.6 | 128 |
| 10000 | 2 | 41.7 | 21.68 / 34.26 / 34.89 / 35.57 | 7.83 / 10.10 / 10.72 / 10.76 | 992.6 | 128 |
| 20000 | 1 | 27.5 | 37.22 / 48.13 / 49.74 / 50.30 | 15.20 / 18.88 / 20.08 / 20.72 | 1093.9 | 128 |
| 20000 | 2 | 25.4 | 39.25 / 52.98 / 55.68 / 61.93 | 16.19 / 21.58 / 27.72 / 29.70 | 1089.8 | 128 |

The driver requests 32 ticks/s using a fixed frame delta. At 20k one
tick per measured frame delivered roughly 25–28 ticks/s in wall time.
These are script throughput measurements. No real-time guarantee is
implied. Auto used Regiment at 1k and Division at the larger sizes.
This synthetic benchmark exercises transport and normal Auto counters.
The guided captures exercise the selected-route overlay separately.

## Measured changes

Development traces exposed three avoidable costs.

1. At 1k, stable-ID ties between disconnected parallel lines led to
   661 searches and 13,757 settled nodes. Directional tie-breaking and
   terminal-pair reuse reduced that to 80 searches and 520 settled nodes.
2. In an early interrupted 20k trial, 14,400 ground searches visited
   425,728 nodes on the first assembly tick. Its duration was 1,153 ms.
   The 192-start budget and checked straight approach reduced the
   whole 128-tick fixture to 100 general searches and 1,395 visited
   nodes for the contact approaches. The highest tick in the next
   development trace was 24.45 ms. These exploratory runs overlapped
   builds and changed schedules. They are work diagnostics. Use the
   quiet measurements above for final latency.
3. A single passenger leaving and returning formerly triggered 79
   source visits each time in the split-formation test. Each transition
   now visits one changed source. The cache also updates related
   formation fractions. Tests compare totals, local and higher
   presences, summaries and anchors with a full rebuild.

At 20k the median simulation tick during rendered rail travel was
15.2–16.2 ms. Median PostUpdate time was another 13.1–13.8 ms. The
128-frame window processed 505,196 macro source visits, including
repeated notices as ground orders and rail events changed. The
remaining cost includes those presentation updates and waiting work
at saturated terminals. Dispatch itself took about 80 ms headless.
Long non-axial walks and difficult terrain can still require the full
friendly solver. V1 does not model moving train sprites, track
construction, rail freight economics or AI railway operations.


## Presentation V2 comparison with rail idle

The reference build came from `20ab33c`. Its Git tree matches
`e779fc1` exactly. Both executables ran the same 1920 × 1080
script. The validator checked the authoritative digests, automatic
zoom levels, counter counts and 368 fixed ticks over 900 frames.
The first two pairs ran in increasing then decreasing roster size.
The 1k and 20k results varied enough to warrant two more pairs at
both endpoints, including a run with the candidate first. All trials
are retained. Each cell shows median FPS for reference / candidate.

| Units | Strategic | Operational | Tactical | Crowded | Crowded pan | Active march | Combat |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1000 | 262.3 / 255.8 | 259.1 / 245.2 | 232.0 / 235.1 | 253.4 / 216.5 | 231.5 / 206.4 | 142.1 / 128.7 | 227.0 / 210.7 |
| 5000 | 215.1 / 219.9 | 178.5 / 172.6 | 183.5 / 216.1 | 188.5 / 201.9 | 178.9 / 180.6 | 57.5 / 60.0 | 180.9 / 175.2 |
| 10000 | 185.7 / 210.3 | 139.9 / 147.9 | 156.2 / 199.2 | 150.9 / 154.3 | 129.4 / 127.4 | 33.3 / 34.5 | 138.5 / 146.9 |
| 20000 | 161.1 / 157.4 | 132.1 / 129.4 | 170.7 / 168.6 | 115.7 / 122.4 | 101.1 / 102.1 | 19.6 / 20.2 | 110.0 / 110.1 |

[Paired medians](evidence/strategic-transportation-v1/comparison.csv) ·
[Per-run timings, memory and work](evidence/strategic-transportation-v1/presentation.csv)

At 20k, crowded FPS rose 5.8%, panning rose 1.0% and active march
rose 2.9%. The strategic, operational and tactical medians fell by
2.3%, 2.1% and 1.2% respectively. At 5k and 10k, crowded FPS rose
7.1% and 2.3%. Results at 1k are less favourable. Crowded FPS fell
14.6%, panning fell 10.8% and active march fell 9.5%. Static crowded
runs ranged from 189.2 to 262.2 FPS on the reference and from 197.6
to 238.2 FPS on the candidate. There were no macro source visits in
that static phase. The spread leaves the cause of the smaller-roster
slowdown unresolved. The measurements do not establish an improvement
at every size.

For historical context, the [original V2 study](presentation-scalability-v2-verification.md)
recorded 113.5 → 182.4 FPS in the 1k forced crowded view and
8.6 → 114.1 at 20k. The new medians of 216.5 and 122.4 retain the
large improvement over pre-V2 rendering. Use the paired table above
for the effect of this branch, since timings vary between sessions.

At 20k, ordinary ground movement occupied frames 720–737. The worst
frame in all four candidate runs was 725, when many units changed
hexes at once. The same spike appears in the reference. On the
candidate the simulation tick took 58.2–59.9 ms, micro counters
47.2–53.2 ms and macro counters 42.3–44.3 ms. The enclosing Update
and PostUpdate stages took 102.3–105.9 and 81.6–90.1 ms. These
measurements overlap. Adding the stages and individual systems would
count some work twice. Grouped physical moves and their counter
updates remain the largest observed stalls.

The three analysis results were regenerated from the archived raw
files and matched their original outputs byte for byte.

## Responsibilities and review

Four specialists used `gpt-6.3-astra` at high reasoning effort with
no model substitution or nested delegation. Parallel read-only audits
preceded shared contracts and edits in separate detached worktrees.

- A audited map provenance and implemented the optional definition,
  graph indexes, access checks and bounded route search.
- B implemented the ticket lifecycle, shared capacity leases, assembly,
  interruption and local ground movement.
- C implemented the player controls, overlay, phase summaries,
  contextual help and two guided reviews.
- D implemented the independent process replay, simultaneous combat
  fixture, native and headless profiling and validation tools.
- The lead integrated the branch, country commands, save V16, passenger
  invariants, formation tests and incremental counter changes, ran the
  coordinated builds, compared the profiles and verified native captures.

Independent reviews by A and D led to additional checks on the Free
Play binding, stale selection, in-transit command membership and
availability for ground duties. The final suite includes a mixed
order with engaged members. Their combat and prior ownership survive
rejection while eligible members travel.
