# Project Echelon · Player Command Authority V1 verification

[Controls and guided smoke tests](player-command-authority-v1.md) ·
[Commands](evidence/player-command-authority-v1/commands.md) ·
[All changed files](evidence/player-command-authority-v1/files.txt) ·
[Pointer traces](evidence/player-command-authority-v1/pointer-traces.json) ·
[Paired measurements](evidence/player-command-authority-v1/performance.jsonl)

## What changed for the player

On the original `83b7a72` build the same hostile click on (1, 2) created a
[front and objective](evidence/player-command-authority-v1/old-independent.png)
for an independent Division. With a Corps line it
[refused the advance](evidence/player-command-authority-v1/old-assigned.png).
In the new build both orders were accepted while paused. The Corps retained
its line. The independent Division finished with zero fronts. Neither
needed approval. Movement and the change of control occurred after
the clock resumed.

## Free Play through the map

The native debug harness opens Northern Italy Free Play with the normal
roster. It positions the camera, locates rendered faces and drives the
production pointer and keyboard handlers. For the assigned cases the
setup uses the command tray to create a Corps and draws a line through
the frontline tool. It leaves the Division on that line for the attack.
No review opening or injected attack command supplies the outcome.

| Side and HQ | Initial duty | Target | Contact tick | Capture tick and first holder | Still held at tick |
| --- | --- | --- | ---: | --- | ---: |
| A 1090 | Independent | (1, 2) | 46 | 86 by 1004 | 134 |
| A 1090 | Corps line | (1, 2) | 46 | 86 by 1004 | 134 |
| B 2090 | Independent | (−1, −2) | 44 | 84 by 2001 | 132 |
| B 2090 | Corps line | (−1, −2) | 45 | 88 by 2005 | 136 |
| B 2090 | Corps line, shared HQ stack | (−1, −2) | 44 | 84 by 2001 | 132 |

The initial B assigned run could not find an exposed HQ. The new Corps
shared the Division's position. The follow-up used a different second
Division to expose the HQ, then repeated the original setup through the
[named HQ in the stack](evidence/player-command-authority-v1/stacked-hq.png).
The holder in the exposed case changed to 2001 by tick 136.

[Corps order](evidence/player-command-authority-v1/corps-order.png) ·
[Battle](evidence/player-command-authority-v1/battle.png) ·
[Held objective](evidence/player-command-authority-v1/corps-held.png) ·
[Box selection](evidence/player-command-authority-v1/box.png) ·
[Resume plan](evidence/player-command-authority-v1/resumed.png)

A second input route used actual Windows mouse events in the passive
unassigned A trial. The first HQ release selected unit 1090. The second
selected Division 110. Right-click yielded a 10/10 receipt, including a
friendly position for the HQ. The independent Windows trial matched the
first row. The user stopped Computer Use with Escape during the assigned
Windows trial. The assigned rows above used Bevy pointer events. A separate
selection run selected a single HQ, dragged a rectangle, cleared the
selection on empty ground, selected the Division, attacked and handed it
back with **Resume plan**, without Escape.

The traces retain actions and outcome checkpoints. The images are stills.
There is no continuous video. Native trials used successive integration
builds. The final changes tightened receipt assertions, corrected the
Ctrl timing boundary and refined guidance. The full desktop sequence
was not repeated after those changes.

## Simulation, guides and independent review

The deployed Army test starts orders at tick 600. A occupied (1, 1) at
617 and held through 737. B occupied (0, −6) at 607 and held through 727.
Save/load and fresh-process replay matched on both sides for both the
manual and the separately reviewed routes. The simulation tests also cover
effective Battalion through Army Group recipients, reserves, active
offensives, attachments, loan return, casualties, battle groups, redirect,
append, command ownership, failed contact and rejected replacement.
Echelon coverage above Division comes from tests of the simulation and
selection logic. Only the Division attack has the full native pointer
matrix above.

Two guided openings were exercised through rendered controls. In
`march-direct` the box selected 1002, 1003 and 1008 and unit 1006 reached
the march target at tick 77. In `v12-defended` units 1004, 1006 and 1008
occupied the objective at tick 86. The guide reads the issued order and
physical result. Its navigation cannot grant an order or complete an
untaken action. The remaining openings have a [smoke checklist](player-command-authority-v1.md#guided-smoke-tests).
The assigned Piacenza guide has a capture mode, but it and the broad
advance, drawing, transfer and loan lessons did not receive full desktop
playthroughs in this run.

All four specialists used `gpt-6.3-astra` with high reasoning effort.
The initial audits were read-only. Implementation was isolated in four
detached worktrees. The lead integrated on `Player-Command-Authority-V1`.
Review covered rejected-order ownership, mixed Ctrl selection, receipt
identity, culling and guide state. The rendering worktree's local commit
was declined by automatic approval review. The lead inspected the patch
and committed it on the requested branch. No changes to main, player
saves, map packages or dependencies were needed.

| Verification | Outcome |
| --- | --- |
| Rust 1.98.0 workspace formatting and direct formatting of 41 included sources | Passed |
| Workspace check and strict all-feature Clippy | Passed |
| Standard workspace tests, all targets | 1,963 passed |
| Focused macro and overview | 36 and 24 passed |
| App opt-in tests, excluding worker entry points | 31 passed |
| Non-app release opt-in tests with the exclusions in the command log | 134 passed including child test processes |
| Focused player orders, guided tests and deployed replay | 16, 7 and one parent with four successful replay workers |
| Mapgen help | Exited successfully without generating assets |
| Release app build | Succeeded with 31 warnings for unused imports and probe helpers |

Focused and child counts overlap the other suites. The opt-in pass skipped
standalone measurement filters and the historical checkpoint writer.
Older developer scripts that relied on a plain right-click to propose a
persistent plan need to select the planning tool explicitly.

## Scale comparison

The Windows host reported an AMD Ryzen 9 5900X, 24 logical processors
and Radeon RX 6900 XT. Each row compares release builds on the same
synthetic physical roster at 1920 × 1080, with automatic vsync disabled.
The baseline is `83b7a72` with only the instrumentation described in the
[command log](evidence/player-command-authority-v1/commands.md). The
integrated build contains all Rust changes through `76ff201`. Both builds
ran consecutively for each roster size without a concurrent Cargo build
or second copy of the game. The earlier baseline recorded with another
game running is excluded.

Each process visited four views, each with 30 steady frames, 30 panning,
30 with OOB queries and 60 with one simulation tick per frame. Strategic,
operational and tactical use Auto at orthographic scales 2.5, 0.85 and
0.4. Crowded forces Tactical at 2.5. This last case stresses the number
of visible counters at the widest zoom. The normal view changes are based
on projected size with 36/44 and 72/88 pixel thresholds.

Strategic summaries count each regional force once under its effective
Army or independent Corps where available. Operational counters show
formations. Tactical faces and selection share projected physical units.
The changes remove hidden per-unit symbol and badge trees, reuse visible
counter pools and update cached rows when their source changes. The
simulation keeps the entire roster. A zero micro-stack source visit count
indicates a clean cache during that sample.

## Measured frame intervals

Each cell shows milliseconds at p50 / p95 / p99 / maximum. FPS uses the
mean interval between main-world frames. Each view contributed 149
intervals, excluding transitions. The reduction compares medians.

| Units | View | Baseline ms | Integrated ms | FPS before → after | Median reduction |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1,000 | strategic | 8.51 / 13.54 / 19.29 / 20.87 | 3.30 / 4.38 / 5.39 / 7.59 | 109.76 → 293.34 | 61.3% |
| 1,000 | operational | 8.88 / 10.34 / 13.62 / 14.30 | 3.69 / 5.01 / 8.74 / 29.04 | 112.49 → 246.16 | 58.5% |
| 1,000 | tactical | 9.15 / 10.12 / 11.43 / 18.61 | 3.56 / 4.94 / 8.01 / 14.42 | 111.88 → 259.3 | 61% |
| 1,000 | crowded | 9.98 / 19.05 / 32.30 / 57.29 | 5.82 / 16.50 / 22.73 / 57.65 | 87.18 → 125.15 | 41.7% |
| 5,000 | strategic | 28.77 / 34.91 / 40.27 / 45.24 | 4.41 / 6.25 / 10.71 / 12.79 | 34.09 → 217.78 | 84.7% |
| 5,000 | operational | 29.03 / 39.70 / 50.58 / 52.50 | 7.18 / 11.17 / 27.14 / 86.44 | 32.91 → 120.12 | 75.3% |
| 5,000 | tactical | 29.82 / 35.38 / 46.61 / 48.22 | 5.45 / 9.29 / 26.78 / 31.74 | 33.08 → 165.37 | 81.7% |
| 5,000 | crowded | 36.66 / 104.44 / 167.47 / 285.32 | 18.40 / 113.92 / 170.04 / 338.26 | 20.99 → 27.32 | 49.8% |
| 10,000 | strategic | 48.59 / 63.50 / 73.06 / 81.06 | 4.98 / 7.09 / 13.57 / 17.64 | 18.89 → 188.46 | 89.8% |
| 10,000 | operational | 50.73 / 63.55 / 64.53 / 65.21 | 8.31 / 15.94 / 45.09 / 120.18 | 18.61 → 94 | 83.6% |
| 10,000 | tactical | 56.30 / 64.89 / 71.11 / 77.19 | 5.42 / 9.59 / 21.87 / 33.78 | 17.68 → 159.54 | 90.4% |
| 10,000 | crowded | 78.20 / 228.35 / 382.73 / 874.39 | 38.82 / 277.81 / 455.57 / 627.27 | 9.78 → 11.62 | 50.4% |
| 20,000 | strategic | 115.39 / 162.53 / 187.53 / 195.15 | 6.61 / 11.90 / 14.73 / 31.85 | 8.35 → 139.15 | 94.3% |
| 20,000 | operational | 116.00 / 147.76 / 161.77 / 164.85 | 9.82 / 19.33 / 34.47 / 121.55 | 8.67 → 84.12 | 91.5% |
| 20,000 | tactical | 99.30 / 169.34 / 183.80 / 223.54 | 6.17 / 11.83 / 20.75 / 32.71 | 8.61 → 137.92 | 93.8% |
| 20,000 | crowded | 137.60 / 445.46 / 770.61 / 1459.86 | 66.39 / 434.62 / 532.08 / 964.92 | 5.39 → 7.83 | 51.8% |

## Memory, visibility and simulation work

Each pair lists baseline → integrated. Working set and private memory
are the largest process samples in each view in MiB, taken about every
20 ms. Entity counts are peak total ECS entities. Counters are the maximum
visible counter faces. Visits count physical sources read by the micro-stack
cache during each 150-frame view.

| Units | View | Working set | Private memory | Entities | Counters | Visits |
| ---: | --- | ---: | ---: | ---: | ---: | ---: |
| 1,000 | strategic | 923.7 → 822.5 | 1,299.4 → 1,175.2 | 28,616 → 10,864 | 26 | 60,000 → 0 |
| 1,000 | operational | 928.8 → 862.6 | 1,305 → 1,215.4 | 28,616 → 10,864 | 74 | 60,000 → 0 |
| 1,000 | tactical | 946.4 → 849.6 | 1,322.5 → 1,207.4 | 28,616 → 10,864 | 88 | 60,000 → 0 |
| 1,000 | crowded | 1,059.9 → 954.8 | 1,666.5 → 1,310.9 | 28,616 → 10,864 | 567 | 60,000 → 0 |
| 5,000 | strategic | 1,705 → 846.5 | 2,423.6 → 1,212.4 | 116,816 → 27,064 | 67 | 300,000 → 0 |
| 5,000 | operational | 1,598.9 → 1,026.4 | 2,316.8 → 1,396.1 | 116,816 → 27,064 | 344 | 300,000 → 0 |
| 5,000 | tactical | 1,623.3 → 1,002.5 | 2,342.4 → 1,541.5 | 116,816 → 27,064 | 213 | 300,000 → 0 |
| 5,000 | crowded | 2,603.9 → 2,027.2 | 4,104.1 → 3,152.5 | 116,816 → 54,128 | 2,834 | 300,000 → 0 |
| 10,000 | strategic | 2,315.4 → 886.9 | 3,728.8 → 1,262.9 | 227,066 → 47,314 | 117 | 600,000 → 0 |
| 10,000 | operational | 2,335.4 → 1,142.8 | 3,750.6 → 1,704.3 | 227,066 → 47,314 | 374 | 600,000 → 0 |
| 10,000 | tactical | 2,296.9 → 965.4 | 3,710.4 → 1,605.2 | 227,066 → 47,314 | 215 | 600,000 → 0 |
| 10,000 | crowded | 3,799.5 → 2,685.3 | 6,155.7 → 4,441.4 | 227,066 → 94,628 | 5,668 | 600,000 → 0 |
| 20,000 | strategic | 3,863.2 → 1,028.6 | 5,991.6 → 1,678 | 447,566 → 87,814 | 154 | 1,200,000 → 0 |
| 20,000 | operational | 3,763.1 → 1,251.7 | 5,894.3 → 1,900.5 | 447,566 → 87,814 | 374 | 1,200,000 → 0 |
| 20,000 | tactical | 3,800.6 → 1,217.8 | 5,932.2 → 1,868 | 447,566 → 87,814 | 215 | 1,200,000 → 0 |
| 20,000 | crowded | 6,032.2 → 3,580.6 | 10,230.3 → 6,597.5 | 447,566 → 175,628 | 8,494 | 1,200,000 → 0 |

The checker matched visible counts, tick start and end and backlog on
every frame. The start and end simulation digests also matched for each
roster. Both builds delivered 60 ticks per view and 240 per process with
zero peak backlog under the scripted clock. The [frame CSVs and process samples](evidence/player-command-authority-v1/scale-captures.zip) include the
comparison metadata, with local paths removed.

At 20,000 physical units the strategic view averaged **139.15 FPS** with
a p95 frame time of 11.905 ms. The forced crowded view averaged **7.83 FPS**
with 8,494 visible counters. The strategic mean exceeded the 60 FPS target.
The crowded view remains a bottleneck. Its p95 and p99 regressed at 5,000
and 10,000 units despite faster medians. This is a single paired run on a
stationary synthetic roster. The results measure application throughput.
They do not establish GPU presentation latency, sustained real-time tick
throughput in combat or performance in a 20,000-unit V3 offensive.
