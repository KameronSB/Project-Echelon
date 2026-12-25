# Project Echelon · Combat Support V2 verification

[Walkthrough and screenshots](combat-support-v2.md) · [Rules and historical sources](combat-support-establishments.md) · [Command and AI](combat-support-command.md) · [Engineering and air defence](engineering-and-air-defence-v2.md)

[Commands](evidence/combat-support-v2/commands.md) · [Changed files](evidence/combat-support-v2/files.txt) · [Observed tests and client runs](evidence/combat-support-v2/observations.json) · [Simulation measurements](evidence/combat-support-v2/final-workers.json) · [Native timings](evidence/combat-support-v2/native.json)

## Baseline and scope

`Combat-Support-V2` started at verified main `85acfa18c661d98e7d102a087738c721a04c2e68`. That merge of Artillery V1 and the delivery tip `2cec396d4b02a1f78b5d21d9810530ad8e96d020` have the same tree, `ae409514c17bcbd9c3b9ad4cdade8103112758fb`. Code under test ends at `730ad02`. The baseline release client, debug probes and both command-line workers matched the [archived executable hashes](evidence/artillery-fire-support-v1/observations.json). The old client ran the artillery reserve and reload, role armour and Division redeployment exercises before comparison.

The new roster is optional. The nine openings run on the existing Northern Italy Free Play identity with Country A selected and manual control. Both countries have real specialists. AI tests give the national opponent an explicit grant on this roster in simulation. No exercise silently enables it. The estimator recognises a prepared position. National reviews can prioritise a relevant reserve near observed armour. They do not forecast exact anti-tank losses or give anti-air an air mission.

New saves, preferences and capture files used isolated directories. No maps, dependencies or existing saves changed. The pre-existing working edit to `crates/ech_app/src/presentation_probe.rs` stayed outside the commits. Its SHA-256 was `2CD02BF5BAEF2F749D93D6713E14438E471ECC2D878330C43686B2B0CE9FCC4D` before and after.

## Tests and builds

Windows x86-64, Rust 1.98.0, Bevy 0.20.0, 24 logical processors. The installed Northern Italy V3 manifest reported content hash `66b8c2e34020a8f806e2135bbdd0a781c66697f45afc42235e1343fe0a564f33`.

| Check | Observed result |
| --- | --- |
| Formatting | Workspace format check and direct Rust 2024 check for 41 included sources passed in a clean detached checkout of the code commit |
| Compilation | Workspace all-target check and strict all-feature Clippy passed. Release client check and release build emitted zero warnings |
| Standard workspace | 2,082 passed, 185 ignored across 59 test result lines. Mapgen printed its read-only contract and usage |
| Client filters | Macro 42 passed. Overview 33 passed and one opt-in ignored. Guided, redeployment and support 23 passed |
| Client opt-ins | 35 passed. All 110 openings started paused with the intended roster and the ordinary sandbox reset correctly |
| Release opt-ins | 159 passed including child results. The separate strategic run passed 14 parent tests and two child invocations. The corridor probe passed |
| Live file | The release client saved 112,146 bytes at tick 164. It loaded the same name and canonical state, then observed the second anti-tank duty in the same battle at 168 |

The counts are per command and overlap. Child workers ran under their parent tests. The historical fixture writer was excluded to keep the earlier checkpoints intact. The separate corridor experiment again found that restricting the search can lose reachable endpoints on a map with a gap. The original search bounds stay in force.

**Release diagnostics.** The previous release log had 31 warnings. It built test input helpers and their imports even when their callers were absent. The affected code covered the command tray, OOB hit tests, reinforcement rows, strategic probes, simulation test adapter and hierarchy toolbar. Each helper now compiles under the same conditions as its callers. No blanket warning allowance was added. On this system Vulkan still reports a missing third-party overlay manifest at startup. The V3 overlay still reports 66 unresolved candidate river sides and complete mandatory Po topology. The clients loaded and rendered without changing either installation.

## Rules, integrity and replay

- [Combat](../crates/ech_sim/src/state/combat_support/tests.rs) covers both factions, direct and adjacent support, competing sources and battles, infantry-only opponents, organic and independent weapons, the terrain-adjusted cap, manual orders, crew, equipment losses, supply and personnel replacements. Physical weapons and fractional losses stay with the original unit.
- [Engineering](../crates/ech_sim/src/state/engineering/tests.rs) checks impassable terrain, the selected recipient, expiry, one duty shared between a crossing and defensive combat, reduced equipment, mid-edge saves and the difference between ordinary and strategic movement. The guided infantry pair arrived after 12 and 18 ticks. The defensive exchange added four points. Anti-air units deployed and travelled without recording any air duties.
- [Command](../crates/ech_sim/src/state/fire_support.rs) tests temporary loans, battle groups, authority and automatic return. [Opponent checks](../crates/ech_sim/src/state/opponent/organisation.rs) verify both sides, one admitted reserve per role and protected player orders. The first test assumed the Army included an independent 1st Division. The corrected check verifies both chains. Early synthetic engineer fixtures had only one child in a Regiment. They now use legal rosters.
- [Integrity checks](../crates/ech_sim/src/free_play/support_review/tests.rs) reject impossible fractional losses, effects beyond the equipment allowance and wrong provider types. A movement order immediately cancelled during recovery must still wait at least the original cooldown. The deployment period for light anti-tank and engineers is three ticks. An independently reproduced strategic crossing initially quoted 14 ticks and took 20. A dedicated regression now requires a full 20-tick quote and journey without charging an engineer, for either faction.
- [Replay](../crates/ech_sim/tests/combat_support_replay.rs) loads a genuine V18 file from the earlier native client, re-encodes it byte for byte and matches 25 states through the next 24 ticks. The V19 parent process and a new worker reconstructed from save bytes matched all 49 states from 164 to 212. Only the child inspected specialists on each tick. U1081 supported another exchange and all three indexes remained valid.
- The older 100-Division player checkpoint at tick 24 continued for 256 ticks with 1,000 arrivals and the same final digest. All three V3 traces matched the old executable for 600 ticks each, two repetitions per case. Historical Free Play, handoff, opponent, supply and tactical policy fixtures also ran under the release opt-ins.

## Native input

The release driver passed 38 guided checks through the scenario browser, map and clock controls. They covered all nine support exercises, ten artillery exercises, eight specialised role exercises and eight transport exercises. Three earlier checks covered a direct march, an attack on a defended hex and Auto zoom with stack selection and **Parent**. The driver uses rendered positions and button edges, enters the test save name directly in the dialog model and checks actual simulation results. It never sets success flags. A different file, tick, changed state or skipped prerequisite cannot continue the save guide. The coaching panel and progress are client-local.

The separate Windows desktop run used the passive debug client. An initial click did not select the HQ. A double-click selected U1090 in the overlapping location and **Parent** selected F110. **Redeploy** and a right-click at **(-13, 7)** admitted all ten members. After a screenshot failure the window was reacquired and Space started the paused clock. The command reassembled at tick 75 and remained held at 123. The first hand-back click did not clear the hold. A second click on **Resume plan** was accepted for all ten and the probe exited with PASS. This is one end-to-end OS-input run. The other evidence uses instrumented native clients.

The debug probes used the ordinary pointer and toolbar systems. They covered assigned and independent Divisions, stacked HQ selection and rectangle selection before a hostile order for each country. Both sides reached combat, captured the target and held for 48 more ticks. The separate transport probes reassembled ten members at 75 and 48, held through 123 and 96, then released the orders. The wheel tests kept the selected physical HQ and command authority through Tactical → Regiment → Division → Corps → Regional and back. The Northern Italy V2 capture checked the separate imported macro membership.

## Simulation measurements

The [independent study](evidence/combat-support-v2/headless.md) separates the baseline, isolated movement changes and initial integration. The archived artillery worker had slow synchronised arrivals despite zero route searches after admission. The corrected code updates only changed contact neighbours, tests occupancy once, avoids unnecessary full refreshes on pure transport countdowns and reduces dirty formation summaries in depth order. This removed 54,000 leaf visits on mass transport and 27,000 on the mixed control. Measured tick allocation requests dropped from 818,405 to 646,258 and from 625,350 to 519,131 respectively.

The table below uses the **final code** in a separate serial run after compilation and input checks. It shows the slower of two repetitions for each percentile and the lower active throughput. Active ticks start with movement, combat or loans outstanding. Each trial also ran a physical reference. Peak working set includes setup, reference, simulation and validation. Tick allocation counts and requested MiB come from a separate counting executable, exclude setup and admission and cover all 280 ticks. The artillery controls have a separate allocation comparison above. Dashes indicate that these particular workers ran without allocation instrumentation. The [raw records](evidence/combat-support-v2/final-workers.json) include both repetitions, all-tick statistics, admission costs, work and final digests.

| Roster and orders | Units | Active / delivered | Active tick p50 / p95 / p99 / max (ms) | Active ticks/s | Peak MiB | Tick requests / MiB | Admission searches / nodes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline six roles | 20,000 | 195/280 | 10.3383 / 41.8067 / 52.4548 / 59.6868 | 65.8 | 263.6 | - | 23,000 / 7,361,893 |
| Branch six roles | 20,000 | 195/280 | 12.6472 / 38.2705 / 46.8176 / 55.1381 | 62.7 | 266.5 | - | 23,000 / 7,361,893 |
| Baseline V18 mixed | 20,000 | 209/280 | 11.4389 / 42.6092 / 49.9734 / 61.4772 | 67.5 | 306.8 | - | 23,000 / 5,724,503 |
| Branch V18 mixed | 20,000 | 209/280 | 9.7911 / 36.2042 / 44.5711 / 58.0547 | 77.6 | 309.0 | - | 23,000 / 5,724,503 |
| Baseline V18 mass | 20,000 | 144/280 | 26.6765 / 56.6525 / 77.0207 / 77.6459 | 34.4 | 310.8 | - | 5,000 / 706,000 |
| Branch V18 mass | 20,000 | 144/280 | 23.6706 / 53.3920 / 66.0271 / 68.1777 | 39.1 | 312.6 | - | 5,000 / 706,000 |
| V2 mixed | 1,000 | 209/280 | 0.2652 / 1.0364 / 1.4745 / 2.1532 | 2598.0 | 21.8 | 31,666 / 5.8 | 1,150 / 268,909 |
| V2 mixed | 5,000 | 209/280 | 1.7258 / 7.0773 / 8.6642 / 11.8584 | 411.2 | 83.2 | 136,946 / 33.6 | 5,750 / 1,343,339 |
| V2 mixed | 10,000 | 209/280 | 3.7956 / 15.8320 / 18.8288 / 24.9196 | 189.2 | 160.3 | 264,284 / 66.7 | 11,500 / 2,685,944 |
| V2 mixed | 20,000 | 209/280 | 9.3900 / 35.1626 / 43.8739 / 52.4609 | 78.8 | 311.7 | 520,999 / 133.9 | 23,000 / 5,371,630 |
| V2 mass | 1,000 | 144/280 | 0.6763 / 1.6721 / 2.4911 / 2.7176 | 1234.7 | 22.0 | 36,916 / 6.2 | 250 / 35,300 |
| V2 mass | 5,000 | 144/280 | 4.1649 / 10.3442 / 15.7178 / 16.0644 | 206.0 | 84.0 | 166,570 / 36.6 | 1,250 / 176,500 |
| V2 mass | 10,000 | 144/280 | 11.6363 / 25.3097 / 33.0450 / 34.2842 | 80.5 | 161.9 | 326,820 / 73.3 | 2,500 / 353,000 |
| V2 mass | 20,000 | 144/280 | 23.3343 / 52.2029 / 67.5855 / 67.8002 | 39.4 | 314.9 | 647,090 / 147.1 | 5,000 / 706,000 |
| V2 combat | 1,000 | 128/280 | 0.0198 / 0.6488 / 0.7609 / 1.2244 | 6113.4 | 11.3 | 24,820 / 1.8 | 0 / 0 |
| V2 combat | 5,000 | 128/280 | 0.1066 / 3.5918 / 4.0401 / 6.1167 | 1108.3 | 30.2 | 116,252 / 8.5 | 0 / 0 |
| V2 combat | 10,000 | 128/280 | 0.2485 / 8.7166 / 12.3244 / 13.4419 | 475.1 | 53.9 | 230,207 / 17.0 | 0 / 0 |
| V2 combat | 20,000 | 128/280 | 0.7050 / 20.0989 / 30.5648 / 44.5062 | 194.1 | 100.7 | 457,580 / 34.1 | 0 / 0 |
| V2 loans | 1,000 | 44/280 | 0.0004 / 1.3323 / 1.4021 / 1.4021 | 4244.8 | 12.6 | 33,632 / 6.7 | 0 / 0 |
| V2 loans | 5,000 | 44/280 | 0.0005 / 7.9746 / 8.1758 / 8.1758 | 730.8 | 39.4 | 164,192 / 33.4 | 0 / 0 |
| V2 loans | 10,000 | 44/280 | 0.0006 / 19.2775 / 20.9728 / 20.9728 | 318.4 | 73.0 | 327,256 / 66.8 | 0 / 0 |
| V2 loans | 20,000 | 44/280 | 0.0005 / 38.6413 / 41.7162 / 41.7162 | 146.0 | 137.6 | 653,328 / 133.5 | 0 / 0 |

The final 20,000-unit mixed case delivered all units, including 10,000 under transport orders, with no remaining backlog. Mass transport delivered all 20,000. The combat case completed 1,000 battles, recorded 30,750 anti-tank duties, 30,750 engineering duties and 11,000 artillery pulses. The 24 temporary loans all returned. All 16 final scale cases matched the earlier final state digests. The longer minimum deployment changed when summaries were refreshed. The 20,000-unit mixed case used 693,568 leaf visits instead of 694,315 and mass transport used 1,114,122 instead of 1,115,627. No timed movement needed additional path searches.

The original six-role mixed control repeated the [earlier p99 investigation](artillery-fire-support-v1-verification.md). The archived executable measured 52.45 and 51.80 ms at p99 in this run. The branch measured 43.57 and 46.82 ms. Each run visited 7,361,893 nodes during admission and ended at the same digest. Leaf visits dropped from 837,322 to 810,322. The earlier 77–90 ms result on the archived code did not recur. Median latency varied. The branch measured 9.09 and 12.65 ms against 10.27 and 10.34 ms. Corresponding throughput was 75.9 and 62.7 against 65.8 and 65.9 active ticks per second. Both repeats improved p95 and p99. Only one improved the median.

On the unchanged artillery roster the higher active p99 fell from 49.97 to 44.57 ms in mixed movement and from 77.02 to 66.03 ms in mass transport. Each pair finished with the same state, transport count and route work. The specialist mixed run measured 43.87 ms at p99 and 52.46 ms at maximum. The 106.07 ms maximum from the earlier concurrent build did not recur. Specialist mass transport measured 67.59 ms at p99. Synchronised arrivals can still exceed a frame budget.

A staggered loan expiry can rebuild membership for the entire force. At 20,000 units the eight expiry ticks contributed to 144,000 Battalion summary visits. Forty-four ticks were active. The 41.72 ms maximum is also the nearest-rank p99 for such a small sample. These structural changes occur on assignment transitions.

## Native scale and zoom

Each release capture ran 900 scripted frames at 1920 × 1080 and delivered 368 ticks. A separate game was already running and stayed open throughout. The reports describe this Windows installation. They are unsuitable as hard timing thresholds. Some baseline captures overlapped other CPU work. The final native sweeps ran separately from builds, headless tests and other scripted clients.

The mixed specialist sweep has one HQ, five manoeuvre Battalions, one artillery, one anti-tank, one anti-air and one engineer per Division. Weights and artillery classes rotate. At contact the adjacent defender alternates between an anti-tank Battalion and engineers. This differs from the headless composition with two artillery Battalions per Division. The two control rosters retain their existing compositions and inputs.

FPS is reciprocal mean frame interval measured between frame starts within each phase. Moving covers active movement through arrival. Short phases have fewer than 100 intervals, so p99 can equal the maximum. Peak MiB is sampled process working set. The camera script includes panning, the OOB, dense stacks, a deliberately forced close view, wheel transitions, selection, marches and shared combat. The [machine-readable report](evidence/combat-support-v2/native.json) includes per-phase p50, p95, p99, maximum, entity counts, cache visits, uploads, memory, view counts, ticks, command admission and combat work at every scale. The tick samples measure simulation execution. Frame intervals include presentation and scheduling. The captures did not measure GPU execution time.

| Roster | Units | Regional | Operational | Tactical | Crowded | Wheel | Moving | Combat | Peak MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline roles | 20,000 | 134.6 | 109.4 | 120.7 | 97.9 | 43.7 | 11.3 | 31.9 | 1121.3 |
| Branch roles | 20,000 | 140.6 | 113.4 | 133.8 | 107.0 | 43.7 | 11.7 | 34.7 | 1136.6 |
| Baseline V18 | 20,000 | 85.9 | 85.0 | 100.8 | 83.2 | 33.7 | 11.5 | 24.1 | 1127.9 |
| Branch V18 | 20,000 | 144.4 | 114.2 | 143.4 | 108.2 | 46.5 | 16.8 | 38.9 | 1127.7 |
| V2 | 1,000 | 240.0 | 198.7 | 175.2 | 166.5 | 140.2 | 85.3 | 159.4 | 843.1 |
| V2 | 5,000 | 189.8 | 136.5 | 157.6 | 141.5 | 78.3 | 39.3 | 83.5 | 906.8 |
| V2 | 10,000 | 176.3 | 124.7 | 152.1 | 136.7 | 53.7 | 22.2 | 63.2 | 1020.3 |
| V2 | 20,000 | 141.7 | 114.8 | 138.9 | 107.0 | 46.3 | 13.0 | 38.4 | 1148.5 |

| 20,000 units | Phase | Frames | Frame p50 / p95 / p99 / max (ms) | Simulation sample p50 / p95 / p99 / max (ms) |
| --- | --- | ---: | ---: | ---: |
| Baseline roles | wheel | 71 | 19.30 / 45.88 / 57.23 / 57.23 | - |
| Baseline roles | movement.active | 18 | 80.54 / 170.03 / 170.03 / 170.03 | 12.74 / 55.72 / 55.72 / 55.72 |
| Baseline roles | combat | 63 | 10.55 / 102.20 / 120.59 / 120.59 | 0.03 / 12.93 / 14.00 / 14.00 |
| Branch roles | wheel | 71 | 20.28 / 41.90 / 57.70 / 57.70 | - |
| Branch roles | movement.active | 18 | 84.38 / 159.86 / 159.86 / 159.86 | 10.29 / 48.21 / 48.21 / 48.21 |
| Branch roles | combat | 63 | 10.23 / 84.92 / 101.21 / 101.21 | 0.03 / 11.38 / 17.25 / 17.25 |
| Baseline V18 | wheel | 71 | 25.59 / 62.90 / 66.69 / 66.69 | - |
| Baseline V18 | movement.active | 36 | 63.55 / 206.15 / 247.81 / 247.81 | 14.26 / 53.79 / 55.94 / 55.94 |
| Baseline V18 | combat | 63 | 15.78 / 124.89 / 135.57 / 135.57 | 0.05 / 17.03 / 21.72 / 21.72 |
| Branch V18 | wheel | 71 | 17.91 / 41.88 / 52.88 / 52.88 | - |
| Branch V18 | movement.active | 36 | 44.37 / 154.39 / 177.04 / 177.04 | 9.09 / 36.57 / 38.33 / 38.33 |
| Branch V18 | combat | 63 | 9.19 / 75.49 / 80.17 / 80.17 | 0.03 / 11.24 / 12.36 / 12.36 |
| V2 | strategic | 149 | 6.61 / 8.54 / 13.22 / 37.98 | 0.01 / 0.02 / 30.45 / 30.45 |
| V2 | operational | 149 | 7.88 / 11.70 / 21.70 / 25.18 | 0.01 / 0.02 / 0.02 / 0.02 |
| V2 | tactical | 149 | 6.29 / 9.64 / 13.42 / 55.20 | 0.01 / 0.02 / 0.02 / 0.02 |
| V2 | crowded | 149 | 8.36 / 11.56 / 20.70 / 53.30 | 0.01 / 0.02 / 0.02 / 0.02 |
| V2 | wheel | 71 | 18.45 / 41.64 / 52.83 / 52.83 | - |
| V2 | movement.active | 24 | 73.96 / 160.08 / 168.62 / 168.62 | 13.09 / 34.14 / 44.55 / 44.55 |
| V2 | combat | 63 | 9.37 / 77.81 / 78.67 / 78.67 | 0.17 / 11.87 / 12.80 / 12.80 |

### What held up movement

The 20,000-unit specialist run admitted orders in 385.70 ms before the scored movement phase. It started with 19,300 moving units, including 9,600 strategic journeys. There were 4,800 four-unit stacks at contact. The 100 battles used 800 anti-tank duties, 800 engineer duties and 650 artillery pulses. The anti-air count stayed at zero duties at every size. No phase reported any tick backlog or discarded time. The script schedules ticks explicitly and cannot establish a sustained real-time game speed.

Across the 24 active frame intervals, the simulation batch averaged 17.30 ms. Updating the micro and macro views averaged 22.41 and 15.11 ms respectively. Formation projection took 0.31 ms. Frame 731 had the slowest interval at 168.62 ms. Its batch took 45.08 ms, its micro update 61.55 ms and its macro update 35.49 ms. These timings sit inside the main schedule. The counter updates during simultaneous movement remain expensive. The wheel sweep visited zero micro or macro source records and wrote 82 images.

The six-role and artillery comparisons used the same camera, input, authority digests, tick delivery and selection at each size. In all 80 paired phase comparisons, micro and macro visits, view counts, peak faces, counter roots added, image writes and uploaded bytes were identical. Active movement FPS was higher in each pair. The six-role control at 20,000 increased from 11.3 to 11.7 FPS. Its maximum combat tick rose from 14.00 to 17.25 ms despite a lower p95. At 5,000 the artillery wheel run recorded 8.7% fewer frames per second. There was no consistent slowdown across sizes.

The large apparent gain over the busy 20,000-unit artillery baseline should be treated cautiously. The [previous release report](artillery-fire-support-v1-verification.md) measured 17.6 FPS for movement with that roster. This branch measured 16.8 FPS, with 38.33 ms maximum simulation time versus the earlier 41.42 ms. The specialist roster measured 13.0 FPS during 24 movement intervals versus 36 intervals for the artillery roster. The counts of arrivals per frame and movement profiles differ. Comparing those two rates alone cannot establish the cost of support.

## Contributions and limits

Four specialists ran with the requested `gpt-6.3-astra` model and High reasoning. All four settings were available and accepted. There was no fallback and no nested delegation. Parallel read-only audits preceded the shared unit, phase, membership and pricing contracts. Each specialist worked in a separate detached worktree. The lead reviewed the patches and integrated them on the development branch.

| Responsibility | Contribution |
| --- | --- |
| A | Catalogue and historical establishments, organic and specialist anti-tank, adjusted armour cap, equipment, personnel and supply tests |
| B | Individual river pricing, prepared defence, passive air-defence interface, scarcity, expiry and recovery checks |
| C | Hierarchical support and V3.1 reviews, focused notifications, symbols, inspectors, formation and battle summaries. The lead integrated the staged files directly after automatic review could not confirm authorisation for C’s local commit |
| D | Independent verification, movement and allocation profiling, contact and summary optimisations, fresh-process replay and the strategic ETA correction |
| Lead | Shared physical ledger, save V19, roster, staging and all nine guided exercises, build diagnostics, integration, cooldown and validation fixes, final tests, desktop input, screenshots and measurements |

The balance values apply equally to both countries and need playtesting. The earlier rosters deliberately keep their previous organic combat behaviour. Equipment is tracked at Battalion level and personnel replacements do not recreate it. Air defence remains a readiness interface. Preparation affects a single exchange. There are no aircraft, interception outcomes, permanent fortifications, repair projects, rail infrastructure, economy changes, recruitment overhaul, formation design screen or networking. The [architecture notes](architecture.md#combat-support-v2) identify the extension points.
