# Project Echelon · Presentation Scalability V2 verification

[Player guide and five-minute check](presentation-scalability-v2.md) ·
[Commands](evidence/presentation-scalability-v2/commands.md) ·
[Changed files](evidence/presentation-scalability-v2/files.txt) ·
[Input traces](evidence/presentation-scalability-v2/input-traces.txt)

## Why ordinary zoom got stuck

The V1 benchmark changed camera scale programmatically. In the paused Free Play
reproduction the wheel was over U1090. The UI surface consumed the wheel,
the scale stayed at 0.3395956 and the trace never left Tactical. The selected
counter still needs to own a click. The input router now distinguishes a
map face from any overlapping panel for the wheel and middle drag. An
open member list owns its own scroll. Auto measures the projected map
after the camera update. The nearest camera limit is 0.16 in ordinary play.

The debug wheel probe issues Bevy line-wheel messages over a projected HQ,
a HUD control and terrain. It sets up a reproducible view and clicks the
actual HQ rectangle. In both countries the wheel moved over the HQ, stayed
put over the HUD and recorded Tactical → Regiment → Division → Corps →
Regional → Corps → Division → Regiment → Tactical. U1090 or U2090 stayed
selected and simulation equality held. [Country B](evidence/presentation-scalability-v2/side-b.png)

A separate [Windows click](evidence/presentation-scalability-v2/windows-click.png)
used desktop input in a paused Free Play session. A ten-line wheel movement
over a Division reached Tactical and a click selected U1004. The first fast
drag sampled identical press and release coordinates and selected no box.
The fix consumes the original press when raw cursor movement and button
edges arrive in one frame. It rejects a drag starting over a panel, an
interrupted gesture and a counter endpoint. The physical Escape key stopped
desktop automation before a second live drag. **The corrected fast drag has
scripted coverage only.** The Windows observer made no camera, selection
or clock changes. The first trace is kept as a failed reproduction.

## Gameplay and presentation checks

| Check | Evidence |
|---|---|
| Zoom, authority and replay | `overview_wheel_keeps_both_sides_orders_through_offscreen_movement_and_reload` runs both factions with real orders out of view. It compares state with replay, cache contents with full reconstruction, formation and recipient IDs, zero fronts, save continuation and Resume plan. |
| Hierarchy | Tests split a real Division 6/9 and 3/9, exercise actual Corps and Army parentage, independent and ad hoc groups, physical HQ exclusions, reserves, loans, expiry and visibility. The high-count benchmark has no actual Corps or Armies. A tier label alone cannot prove roll-up. |
| Stacks | Exact mixed HQ and Battalion rows, select-all, Ctrl-toggle, HQ double-click, disabled and recycled rows, selection through zoom, stable ancestor normalization, outside dismissal and no extra commands. The [guided screenshot](evidence/presentation-scalability-v2/stack.png) shows the two-HQ list. |
| Drag | The Windows event regression covers both edges together and release on a later frame at 1.25 UI scale. It checks panel and batched counter endpoints, returning to the origin, extra presses, focus loss, camera movement and an active order tool. The guided march selected U1002, U1003 and U1008 through the rendered map and reached the destination. |
| Manual attacks | Native admissions accepted ten of ten recipients for both countries. Assigned runs retained one front and unassigned runs retained zero. Side A captured at tick 86 and held at 134. Side B assigned captured at 88 and held at 136. The [Side B stacked case](evidence/presentation-scalability-v2/side-b-combat.png) held at 132. Combat, hold, transfer, invalid-recipient and Resume plan tests also ran. |
| Guide | The live guide observed the same nine Battalion IDs plus HQ U1490 through all tiers. It saw the shared stack, physical HQ U1090 and Parent F110. The automated visual check ends there. The loan and return are separate membership, guide, save and expiry tests. |
| V2 | The native Italy probe captured close, dense, breakdown, terrain-only and restored views. It checked idle cache stability, unchanged game state and an empty command queue. Clipped membership tests use the checked-in footprint. |
| Context help | `ECH_HELP_AUDIT=1` checked every visible retained button in the exercised menus, HUD and guide, logging at least 128 distinct button entities in one run. Tests also check recycled action bindings, disabled help, clamping, shelf ancestry and shortcuts. The audit checks registrations. Wording across all possible states still needs human review. |

**Verification totals.** Formatting, direct rustfmt on 41 included files,
workspace check and strict all-targets/all-features Clippy passed. Workspace
tests passed 1,984 cases including 913 in the app. Focused runs passed 39
macro, 30 overview, nine guided, 31 opt-in app, 16 manual-order, one tactical
authority and 134 non-app release opt-in tests. These filters overlap.
The map tool printed its usage. The recurring V3 warning about 66 unresolved
candidate river sides predates this change. The mandatory Po topology
was complete. No map assets, simulation rules, dependencies or saves changed.

## Benchmark design

The [prior release results](player-command-authority-v1.md) are historical
context. The paired reference here is d2b517303670403f2c1351466a95cf4740a91a92
with measurement hooks. Both builds used Windows x86-64, Ryzen 9 5900X
(12 cores, 24 logical processors), Radeon RX 6900 XT (32.0.21043.1005),
1920 × 1080, effective scale 1, AutoNoVsync, Rust 1.98.0 and the locked
release profile. Each process uses a fresh isolated settings directory.
Two quiet A/B pairs reverse the roster order on the second pass. No
compiling, competing game, GPU instrumentation or screenshots during
scoring. A separate 20k pair measures Bevy render scopes. Hardware, driver
and OS scheduling limit generalisation.

Each synthetic roster uses the same coordinates, commands, visibility
and timing harness on both sides. One result is 900 successive frames.

| Frames (inclusive) | Input |
|---|---|
| 0–149, 150–299, 300–449, 450–599 | Strategic Auto at 2.5, operational Auto at 0.85, tactical Auto at 0.4, forced Tactical at 2.5. Each uses 30 stationary, 30 panning, 30 OOB and 60 running frames. |
| 600–647 | Repeated stable-ID selection at close range. The benchmark preserves the old near limit of 0.3 for the identical wheel trajectory. |
| 648–719 | Two continuous wheel sweeps with selection held. |
| 720–783 | Mass movement at 0.85. Seventeen samples still have moving units. The active result includes the eighteenth interval when the last units arrive. |
| 784–835 | Paused dense four-member stacks. |
| 836–899 | Active adjacent combat at 0.4 for all 64 frames. |

Every scored run delivered 368 scripted ticks with zero backlog or
discarded accumulator time. The 1k, 5k, 10k and 20k cases move 965,
4,825, 9,650 and 19,300 units, produce 240, 1,200, 2,400 and 4,800
four-member stacks and sustain 5, 25, 50 and 100 battles. Validation
compares authority hashes at both ends, camera and resolution metadata,
per-frame scale, selected ID, clock settings, movement and combat.
The first comparison rejected a 5k camera translation difference of
0.0000009 world units. Both executables showed both values across repeats.
The validator accepts absolute translation error up to 0.000001, retains
exact rotation, projection and camera scale, and compares every forced
face count and each build's repeated face counts exactly. Negative tests
reject larger camera changes, missing faces, altered recipients, mismatched
activity, timers or state. Reanalysis after archive extraction reproduced
both JSONL files byte for byte.
Scripted tick delivery demonstrates continuity under fixed inputs. It
does not establish sustained real-time simulation throughput.

FPS is total comparable intervals divided by elapsed wall time. The
summary uses the median of two per-run values. Percentiles use nearest
rank within each run. First-to-First intervals exclude phase crossings.
The short windows make p99 and maxima particularly sensitive to outliers.
The main-world schedule excludes command setup, which is reported separately.
Render scopes are asynchronous and can overlap. The CSV and archive retain
per-run peaks, samples and full distributions.

- [Per-phase timings and work](evidence/presentation-scalability-v2/frames.csv)
- [Separate CPU and GPU run](evidence/presentation-scalability-v2/render.csv)
- [Raw releases and reproducible reference overlay](evidence/presentation-scalability-v2/profiles.zip)

The archive retains timing, scale, diagnostic and process memory samples
and the measurement-relevant metadata. Machine paths and unrelated
environment settings are omitted. The memory figures use sampled process
working set and private bytes. Live entities are summed over archetypes.
Allocated entity slots are a separate high-water measure. Faces count
published hit rectangles, including overlapping ones. Allocation evidence
counts new counter roots, image writes and explicit pixel clone bytes.
Whole-process heap allocation events and absolute GPU memory were not
measured. No allocator replacement or unsafe instrumentation was added.

## Results

**20k forced crowding improved from 8.59 to 114.08 FPS (13.28×).**
Panning within the crowded interval improved from 3.45 to 95.30 FPS
(27.60×). All 150 forced frames in every size matched their reference
face count exactly. The 20k peak was 8,494. This is a deliberately
[overprinted stress view](evidence/presentation-scalability-v2/crowded.png).
Use [Auto](evidence/presentation-scalability-v2/operational.png) to read
commands and [Tactical](evidence/presentation-scalability-v2/dense.png)
to inspect stacks.

The 20k strategic and operational runs both exceeded 60 FPS on average
and at p95 frame time. Of 298 comparable intervals across two runs,
two strategic and six operational intervals took more than 16.67 ms.
Occasional stalls remain. Selection, dense stacks and combat
improved at 20k. Continuous wheel input and simultaneous movement
still miss the target.

### FPS by roster, reference → candidate

| Workload | 1,000 | 5,000 | 10,000 | 20,000 |
|---|---:|---:|---:|---:|
| Strategic | 275.6 → 241.2 | 233.3 → 182.2 | 161.2 → 191.7 | 141.9 → 141.2 |
| Operational | 236.1 → 204.8 | 135.0 → 148.2 | 95.7 → 137.7 | 95.1 → 116.7 |
| Tactical | 236.5 → 180.0 | 172.1 → 176.8 | 159.2 → 181.0 | 152.6 → 148.7 |
| Forced crowded | 113.5 → 182.4 | 28.9 → 182.3 | 13.7 → 155.7 | 8.6 → 114.1 |
| Crowded pan | 69.8 → 163.9 | 12.8 → 163.1 | 5.9 → 133.8 | 3.5 → 95.3 |
| Operational OOB | 237.9 → 232.3 | 158.4 → 155.5 | 115.7 → 145.4 | 106.6 → 117.9 |
| Operational stationary | 214.5 → 228.5 | 100.7 → 147.3 | 68.2 → 143.2 | 76.8 → 110.0 |
| Operational pan | 214.8 → 215.2 | 102.5 → 113.1 | 76.1 → 107.5 | 73.8 → 90.2 |
| Operational running | 260.4 → 185.0 | 181.1 → 175.1 | 126.4 → 152.4 | 120.3 → 141.4 |
| Selection | 175.7 → 145.0 | 106.3 → 160.9 | 70.9 → 156.4 | 49.6 → 123.7 |
| Auto wheel | 144.2 → 126.1 | 52.5 → 81.2 | 34.8 → 58.0 | 33.8 → 47.7 |
| Active movement | 116.5 → 118.2 | 39.5 → 56.9 | 22.1 → 32.5 | 16.6 → 19.4 |
| Dense stacks | 232.7 → 191.1 | 141.5 → 157.9 | 119.5 → 153.1 | 94.0 → 124.1 |
| Active combat | 214.1 → 158.9 | 117.9 → 141.9 | 112.8 → 129.9 | 92.3 → 105.6 |

### Frame time at 20k in milliseconds

Each cell gives p50 / p95 / p99 / worst observed. The first three
statistics are the medians of the two nearest-rank results. The last
is the larger of the two maxima. The per-run CSV covers all four sizes
and all 26 windows, including the full 64-frame march and its active part.

| Workload | Reference | Candidate |
|---|---:|---:|
| Strategic | 6.66 / 9.39 / 15.08 / 37.15 | 6.68 / 10.06 / 14.05 / 36.02 |
| Operational | 8.75 / 16.19 / 35.00 / 117.29 | 7.67 / 12.23 / 21.76 / 26.89 |
| Tactical | 5.65 / 9.42 / 20.14 / 32.51 | 6.41 / 10.02 / 12.54 / 18.76 |
| Forced crowded | 52.52 / 425.81 / 576.26 / 1067.25 | 7.95 / 12.02 / 19.52 / 22.01 |
| Crowded pan | 294.73 / 480.97 / 534.61 / 573.19 | 10.18 / 13.93 / 15.57 / 15.92 |
| Operational OOB | 8.61 / 14.55 / 17.46 / 17.50 | 7.43 / 15.89 / 16.50 / 19.89 |
| Selection | 9.63 / 58.58 / 320.12 / 338.02 | 7.90 / 9.94 / 16.18 / 16.79 |
| Auto wheel | 16.94 / 76.96 / 172.44 / 173.24 | 17.53 / 43.13 / 54.10 / 56.00 |
| Active movement | 33.19 / 200.29 / 200.29 / 205.47 | 32.71 / 198.94 / 198.94 / 208.61 |
| Dense stacks | 9.92 / 15.12 / 34.87 / 39.65 | 7.46 / 11.87 / 17.71 / 19.78 |
| Active combat | 9.99 / 13.19 / 42.36 / 44.92 | 8.54 / 11.73 / 43.98 / 45.52 |

### Where the work went

- A crowded pan used to change thousands of retained UI nodes and copy
  counter images. At 20k the forced window created 8,272 roots and
  accounted for 6,273,206,272 bytes of pixel clones. Now it adds zero
  roots and zero pixel clones. Batching enters at 256 required faces and leaves below 192.
  A shared 2× atlas accounts for 6,291,456
  bytes of image writes. Batched quads use three UI order layers and the
  same published rectangles as the pointer path. Ordinary views reuse
  shared artwork and allocate an individual image only when needed.
- Peak sampled working set in that interval fell from 3,575.9 to 980.1 MiB
  and private bytes from 6,593.6 to 1,378.0 MiB. Peak live entities fell
  from 88,201 to 46,848. Static identity and game entities still exist.
  Dormant pins release transform and rendering components. The cache
  rebuilds membership on structural or visibility changes. The main
  projection paths do not rebuild the whole roster on camera motion.
- In the separate instrumented crowded run the median render UI CPU
  scope fell from 6.147 to 0.018 ms and GPU scope from 2.481 to 0.242 ms.
  The main opaque 3D GPU scope stayed near 0.241 ms. The two quiet
  crowded-pan PostUpdate medians fell from 141.0 and 158.9 ms to 8.8
  and 8.4 ms. These scopes measure different parts of a frame.
- The first unscored zoom probe created 6,812 formation and unit roots,
  including 1,345 on each return to Corps. A bounded pool now holds at
  most 1,536 surplus formation widgets for 12 frames after a tier change.
  In both scored sweeps root creation fell from 5,176 to 2,468 despite a
  visible peak of 1,541 versus 920 faces. The wheel window had zero
  micro and macro source visits. Peak live entities rose from 54,688
  to 57,940. Frequent tier changes still require projection and layout.
- Local grouping changes the amount of work in the normal views.
  Operational peak faces changed from 374 to 296 and dense from 99 to 79.
  During active movement the macro update visited 33,900 sources versus
  160,000. The micro path still visited 188,600 in both builds. Rebuilding
  affected partitions and executing real orders remain expensive.
  The largest candidate movement interval was 208.61 ms. The two 20k
  command admissions themselves cost 433.27 and 411.71 ms versus 455.98
  and 434.79 ms. Admission is separately timed on frame 719 and excluded
  from steady movement FPS. The raw traces include the crossing interval.

### Regressions and limits

The 20k strategic median was down 0.5% and tactical down 2.5% against
the matched reference. At 1k most ordinary views regressed, including
tactical (−23.9%) and combat (−25.8%). Strategic at 5k regressed 21.9%.
All of those medians exceeded 150 FPS. Two runs do not establish a
cause for small differences. For example, 20k strategic varied from
125.9 to 156.6 FPS on the candidate. The normal tiers now show different
groups, so the forced comparison is the clearest measure of rendering cost.
High-density manual overrides can still obscure units, and smaller screens
offer fewer visible rows. The exact local list and group switch remain
available. The visibility model stays faction-wide.

## Contributions and review

The lead verified the base and branch, coordinated four read-only audits
before edits, agreed the tier, identity, hit-geometry and measurement
contracts and integrated reviewed changes from four detached worktrees.
All four specialists used the requested `gpt-6.3-astra` model at high
reasoning effort. No fallback or nested delegation was used.

| Owner | Work and review |
|---|---|
| A · zoom | Wheel routing, projection bands, cached geographical partitions and real effective hierarchy. Review corrected lost HQ-only areas and the overlap fixture. |
| B · rendering | Shared artwork, dense atlas, lazy pins, dirty projection, caption reuse and diagnostics. Review identified remaining tier-change and partition costs. |
| C · stacks | Counted faces, exact local selection, paged access, hover, shelf and personnel guidance. Independent review identified endpoint clicks on coalesced drags, keyboard hover leakage and ambiguous Select all guidance. |
| D · measurement | Extended workload, validation, two-faction replay and guided steps. Independent review checked the unscored capture against the reference and found the Corps widget churn. |
| Lead | Universal tooltip registry, input and command integration, Parent visibility, session cleanup, raw drag handling and tests, bounded cross-tier reuse, final builds, native probes, paired profiling and evidence. |

Only the development branch was published. The [reviewed file list](evidence/presentation-scalability-v2/files.txt)
includes the code, tests, scripts and evidence. No merge into main was performed.
