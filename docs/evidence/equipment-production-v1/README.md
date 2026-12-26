# Equipment and Production V1 acceptance record

[Play the ten walkthroughs](../../equipment-production-v1.md) · [Commands](commands.md) · [Files](files.md) · [Client and replay logs](observations.json) · [Headless results](headless.md) · [Rendered samples and counters](native.json) · [Evidence checks](verify.py)

The development branch starts at `1bfc1cf4e851408b45f484bc4ff7163aacb1a4a7`, the remote main merge of Designer PR #21. Its tree matched Designer `90995aa`. No main update, asset regeneration, dependency change, public rebranding or historical save conversion was required. The four requested gpt-6.3-astra specialists ran at High reasoning with no fallback. They first audited independently, then used detached scratch worktrees and agreed file boundaries.

- **A** built the equipment catalogue, demand, physical holdings, company shares, gun and ammunition safeguards and conservation tests. A reviewed the integration and found the country setup validation gap.
- **B** built factory and steel accounting, the bounded national policy and switch and save checks. B's independent review identified a last-weapon combat lock, an organic gun eligibility gap and guide checks that were too permissive.
- **C** built the production and stockpile panels, equipment inspector, priority navigation, HUD, actor-change safeguards and control hooks. C reviewed the exercise openings and shared the hierarchical priority design.
- **D** independently reproduced legacy and new checkpoints, measured headless and rendered costs, tested route and supply invalidation and deferred hidden tactical rows. The lead integrated all changes, implemented hierarchical distribution and combat and mobility limits, wired commands and V21 persistence, authored ten scenario openings and lessons, reviewed the patches and repeated acceptance on the integrated branch.

## Correctness

| Check | Result |
|---|---|
| Rust 1.98.0 formatting and direct included files | Passed workspace formatting and all 41 discovered includes |
| Workspace check, strict all-feature Clippy and release | Passed. The final release binary hash matches the native runs |
| Workspace all targets | 2,137 passing results across 63 summaries, 193 ignored entries, zero failures |
| Targeted allocation and inventory | 23 passed, including transaction rejection, rotating partial rounds, Army inheritance, loans, last weapon, mobility and recovery |
| Macro, overview and guided filters | 42, 33 and 34 passed. The overview filter also lists one opt-in |
| Application opt-ins | 36 passed, including the entire 130-opening review browser |
| Simulation and non-application opt-ins | 166 passed across 89 summaries. Separate transport and corridor runs passed 16 and one respectively |
| Legacy, equipment and real-terrain replay filter | 12 passing results. Both V20 and V21 matched 105 states each in fresh processes |
| Integrated scale workers | All 16 production, supply, movement and combat cases matched the independent records on every non-timing field |
| Map and client binaries | The mapgen entry point reported its existing no-write behaviour. The application ran the new line lesson through Cargo |

Counts include child-process summaries and overlapping filters. They should not be added together as distinct tests. The opt-in filters exclude worker entry points that are launched by their parent tests, the historical baseline writer and standalone timing probes as recorded in [commands](commands.md). The prior movement checkpoint continued for 256 ticks with identical outcomes. The three V3 scenarios each repeated 600 ticks twice, with byte-identical authority traces against the archived build.

The original Formation Designer, Combat Support V2, artillery and movement baselines passed eight selected exercises. In both builds U1061 contributed six fire support at tick 168 and retained 19 ammunition. Halt kept U1001 at (0, 2) under manual control, the overlapping marker opened battle 1 at (1, 2), the company used 120 people and the reloaded copy retained all 950 required personnel. All ten new guided outcomes came from the running simulation. In particular the artillery example ended with 12 held and 11 operational, the infantry example with 800 kits, and the competing Armies with four and twelve still needed.

## Pointer and display checks

The release client completed all 58 chosen exercises, including ten industry lessons, ten Designer lessons and the existing support, artillery, role, redeployment and tactical workflows. One mixed Division exercise hit the automated frame-attempt limit during the first run. The unchanged release passed its isolated repeat at tick 222, the same tick as the archived Designer client. This is a real harness timing limitation. The separate debug runs cover both countries' assigned and unassigned attacks, stacks, selection, redeployment and zoom, plus the imported Italy overview. [Observed inputs and outcomes](observations.json) retain each client result. The in-app probes use rendered control geometry and ordinary input paths.

A separate Windows Computer Use trial opened the release factory exercise and located its top strip. The desktop tool detected user input when the Production click was attempted. A fresh observation showed that the game was now paused with the OOB open. The test stopped there and left the window untouched. No OS-level production transaction is claimed. The existing optional Vulkan overlay warning and the V3 warning about 66 candidate river sides were visible during development. The map and river files were unchanged.

## Performance

The economy worker and the display trial exercise different workloads. [Headless measurements](headless.md) cover equipment-enabled movement, active combat, prolonged shortages and a single simultaneous issue. At 20,000 units each worker delivered all 280 requested fixed ticks. The independent supply control improved from 38.3 to 69.4 active ticks/s. The equipment-enabled mixed worker reached 59.8 active ticks/s, below the speed-five request of 96. Its peak working set was 323 MiB. It made 399,164 allocation or reallocation requests for 144.96 MiB during those ticks. Every integrated rerun reproduced the same authoritative digest and work. Matched counting and timing records come from the specialist build before final validation and eligibility refinements.

Production uses fixed arrays per country, a bounded set of lines, hourly settlement and one controller review every six hours. Equipment delivery visits the ordered deficit index only on a funded pulse. A 20,000-unit burst visited and supplied 20,000 recipients once. The long shortage still visited 960,000 deficit entries over 48 funded pulses, including unfunded families. A future index by owner and family could reduce those scans. Existing scheduled supply still visits the whole roster. No economy scan was added to rendering. Selection and stockpile views use retained facts and on-demand subtree queries.

The rendered comparison deliberately uses the same specialist and strategic movement scenario on both binaries so the simulation digests can be compared directly. The new economy is exercised in the separate headless matrix and the ten live UI lessons. Each display run contains 900 frames and 368 scripted simulation ticks. The table shows the active movement segment separately from quiet frames. The host was shared with an earlier game session. The additional desktop trial remained open for the later runs. These are local observations, with no guaranteed frame-rate floor. Allocation calls are counted on the headless worker only. Windows resident memory and frame data are sampled separately.

All 16 display trials matched on the two authoritative snapshots per size, movement and command work, map, visible levels, tracked face and battle peaks, and delivered ticks. No backlog or discarded time was recorded in the sampled phases. The launcher's count of co-resident processes is name-filtered and omits the separately named desktop clients.

At 20,000 units the micro-stack update fell from 24.85 to 16.73 ms in the first pair and from 25.56 to 14.55 ms in the repeat. Total active FPS slipped from 11.91 to 11.48 in the first pair, then improved from 11.55 to 13.36 in the repeat. This is evidence of a cheaper cache update, with a variable end-to-end result. Admission still costs about 414-416 ms and remains a visible spike. The 24-frame active segment, macro cache cost and high tail latencies make smooth 20,000-unit movement an outstanding limitation. Movement and combat rates should not be inferred from the much faster quiet views.

### Repeated comparison

Each pair gives archived Designer and integrated candidate FPS in that order. Peak MiB uses sampled process working set for the second pair.

| Units | Moving, first | Moving, repeat | Combat, first | Combat, repeat | Peak MiB, repeat |
|---:|---:|---:|---:|---:|---:|
| 1,000 | 89.72 / 72.56 | 75.19 / 82.02 | 125.76 / 105.89 | 123.27 / 134.13 | 846.90 / 845.70 |
| 5,000 | 39.02 / 28.32 | 36.38 / 36.50 | 87.87 / 70.29 | 82.62 / 80.11 | 902.00 / 902.70 |
| 10,000 | 19.36 / 17.99 | 19.00 / 21.12 | 62.28 / 52.16 | 54.92 / 55.15 | 999.10 / 1,000.00 |
| 20,000 | 11.91 / 11.48 | 11.55 / 13.36 | 32.94 / 32.42 | 33.89 / 37.41 | 1,133.90 / 1,146.60 |

### Active movement cost at 20,000 units

The baseline trace showed repeated tactical text and counter construction under Division zoom. The cache now updates membership immediately and defers hidden Battalion-only faces. Mixed HQ cells remain current. Returning to Tactical rebuilds deferred rows once. Both versions include the ordinary stack browser and automatic zoom. Values below are milliseconds per active frame. The individual timing scopes overlap.

| Run | Mean tick batch | Mean update | Mean post-update | Mean micro cache | Mean macro cache | Movement admission |
|---|---:|---:|---:|---:|---:|---:|
| Designer 1 | 17.42 | 35.90 | 44.14 | 24.85 | 17.00 | 371.52 |
| Integrated 1 | 20.17 | 42.20 | 39.92 | 16.73 | 20.34 | 416.42 |
| Designer 2 | 17.98 | 36.30 | 46.04 | 25.56 | 16.68 | 382.75 |
| Integrated 2 | 17.28 | 35.83 | 34.81 | 14.55 | 17.01 | 413.93 |

### Integrated repeat by camera and activity

Frame percentiles and maxima are in milliseconds. Full before and after distributions, tick costs, work, memory, counts and hashes are in [native.json](native.json). A short active segment can put the same frame at p99 and maximum.

| Units | Phase | Frames | FPS | p50 | p95 | p99 | Max | Ticks |
|---:|---|---:|---:|---:|---:|---:|---:|---:|
| 1,000 | strategic | 149 | 196.59 | 5.00 | 5.84 | 8.14 | 9.10 | 60 |
| 1,000 | operational | 149 | 165.99 | 5.78 | 8.20 | 11.36 | 11.49 | 60 |
| 1,000 | tactical | 149 | 142.57 | 6.20 | 10.06 | 12.34 | 49.60 | 60 |
| 1,000 | crowded | 149 | 149.41 | 5.92 | 9.81 | 11.37 | 50.53 | 60 |
| 1,000 | wheel | 71 | 122.23 | 7.80 | 9.66 | 24.60 | 24.60 | 0 |
| 1,000 | selection | 47 | 131.31 | 7.24 | 10.06 | 17.31 | 17.31 | 0 |
| 1,000 | dense | 51 | 158.61 | 6.17 | 7.23 | 11.49 | 11.49 | 0 |
| 1,000 | mixed, active | 24 | 82.02 | 10.95 | 18.73 | 26.91 | 26.91 | 24 |
| 1,000 | combat | 63 | 134.13 | 7.02 | 9.95 | 11.28 | 11.28 | 64 |
| 5,000 | strategic | 149 | 155.46 | 6.07 | 9.07 | 12.00 | 13.50 | 60 |
| 5,000 | operational | 149 | 114.68 | 7.89 | 11.91 | 15.73 | 16.54 | 60 |
| 5,000 | tactical | 149 | 127.34 | 7.31 | 9.43 | 13.31 | 60.83 | 60 |
| 5,000 | crowded | 149 | 117.35 | 7.94 | 10.28 | 11.96 | 54.04 | 60 |
| 5,000 | wheel | 71 | 65.09 | 14.74 | 23.83 | 27.80 | 27.80 | 0 |
| 5,000 | selection | 47 | 111.60 | 8.68 | 12.75 | 18.05 | 18.05 | 0 |
| 5,000 | dense | 51 | 121.54 | 7.70 | 11.80 | 22.72 | 22.72 | 0 |
| 5,000 | mixed, active | 24 | 36.50 | 25.01 | 54.02 | 54.69 | 54.69 | 24 |
| 5,000 | combat | 63 | 80.11 | 8.24 | 26.45 | 35.92 | 35.92 | 64 |
| 10,000 | strategic | 149 | 130.11 | 7.30 | 9.82 | 14.93 | 22.52 | 60 |
| 10,000 | operational | 149 | 98.03 | 9.49 | 14.26 | 21.73 | 22.02 | 60 |
| 10,000 | tactical | 149 | 113.63 | 7.74 | 11.11 | 20.33 | 74.58 | 60 |
| 10,000 | crowded | 149 | 101.53 | 9.42 | 12.26 | 15.43 | 52.60 | 60 |
| 10,000 | wheel | 71 | 48.85 | 18.34 | 35.16 | 41.49 | 41.49 | 0 |
| 10,000 | selection | 47 | 107.35 | 8.93 | 12.35 | 19.30 | 19.30 | 0 |
| 10,000 | dense | 51 | 101.20 | 8.76 | 13.09 | 32.13 | 32.13 | 0 |
| 10,000 | mixed, active | 24 | 21.12 | 42.18 | 100.90 | 104.06 | 104.06 | 24 |
| 10,000 | combat | 63 | 55.15 | 10.03 | 43.51 | 51.79 | 51.79 | 64 |
| 20,000 | strategic | 149 | 113.72 | 8.43 | 10.52 | 15.29 | 39.51 | 60 |
| 20,000 | operational | 149 | 92.65 | 9.90 | 14.90 | 22.18 | 23.00 | 60 |
| 20,000 | tactical | 149 | 103.73 | 8.45 | 13.42 | 20.10 | 92.92 | 60 |
| 20,000 | crowded | 149 | 86.83 | 10.54 | 14.41 | 20.80 | 55.16 | 60 |
| 20,000 | wheel | 71 | 37.66 | 22.66 | 47.29 | 77.16 | 77.16 | 0 |
| 20,000 | selection | 47 | 90.43 | 10.75 | 13.09 | 20.12 | 20.12 | 0 |
| 20,000 | dense | 51 | 79.94 | 10.75 | 17.86 | 55.98 | 55.98 | 0 |
| 20,000 | mixed, active | 24 | 13.36 | 68.94 | 154.84 | 162.98 | 162.98 | 24 |
| 20,000 | combat | 63 | 37.41 | 10.87 | 75.21 | 82.07 | 82.07 | 64 |
