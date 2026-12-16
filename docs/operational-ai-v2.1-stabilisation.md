# Project Echelon · Operational AI V2.1

16 December 2026 · [Player checks](#try-the-openings) · [Timings](#release-measurements) · [Reproduction](#verification-commands) · [Files](#changed-files)

The main gameplay fix prevents a withdrawn Division from keeping its former attack active. The new review menu opens 14 playable positions. Across three release comparisons, typical tick time fell by 29% at Milan and 20% with five concurrent fronts. The slowest Rejoin ticks still exceeded 33 ms.

## Try the openings

Use the installed [Northern Italy V3 package](northern-italy-v3-package.md). In a fresh PowerShell window at the repository root on `Operational-AI-V2.1-Stabilisation`, launch with a separate save and layout directory.

```powershell
$root='E:/Project-Echelon/target/v21-player'
$env:CARGO_TARGET_DIR="$root/build"
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
New-Item -ItemType Directory -Force -Path $env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
cargo run --locked -p ech_app
```

Click **Scenarios → Developer / Legacy → Gameplay review**. Click a row, then **Resume** when ready. Save an existing game before confirming replacement. Each row starts Northern Italy — Free Play, admits the opening commands and advances to the named tick. An AI row grants only the other country to the computer. Ordinary Free Play still starts paused at tick 0 with manual control by default. Reviews add no scenario ID, save field or special continuation rule.

![The fourteen paused openings](images/operational-ai-v2.1/reviews.png)

| Opening and CLI key | Tick | What to check |
| --- | ---: | --- |
| [Milan · first split](images/operational-ai-v2.1/milan.png) · `milan` | 102 | Select A Army 1 → Inspect → Operations. The two Corps cover the primary. A separate pocket has no assigned Corps. |
| [Two pockets](images/operational-ai-v2.1/continued-responsibility-page-two.png) · `continued` | 192 | Click **Next sectors**, then **Show on map** and [Inspect Corps](images/operational-ai-v2.1/continued-inspected-corps.png). Return through the parent card. |
| [Stalled advance](images/operational-ai-v2.1/stalled.png) · `stalled` | 384 | Inspect A Corps 1. Two capacity blocks, the first at (6, −5), and a retained failed contact at (7, −5) explain the stop. One of four targets is held. |
| 3rd Division sent in · `relief` and [First pocket cleared](images/operational-ai-v2.1/reduction.png) · `reduction` | 102, 175 | The independent Division has its own orders to take the pocket. Compare with the unassisted opening. |
| B tries to reconnect · `rejoin` and [Link restored](images/operational-ai-v2.1/merged.png) · `merged` | 102, 197 | B advances. Generation 35 merges component 2 into 1. Component 3 remains separate. |
| Approach warning · `approach` and [Breakthrough](images/operational-ai-v2.1/breakthrough.png) · `breakthrough` | 130, 172 | Compare the defensive priority and reinforcement demand. Open the involved battle from Operations. |
| B leads · play A and [A leads · play B](images/operational-ai-v2.1/coordination-as-b.png) · `coordination` | 295 | Open the AI brief to compare the lead Corps with the one holding. Pause and choose **Country → Take over** to take control. |
| [A waits](images/operational-ai-v2.1/choice.png) · `choice` and [A counterattacks](images/operational-ai-v2.1/counter.png) · `counter` | 226 | From the same day-two position the AI selects a different lead and objective in response to A's orders. |
| [B loses ground](images/operational-ai-v2.1/recapture.png) · `recapture` | 258 | Compare the previous completion with the cells currently held. |

The [CLI checklist](operational-ai-v2-player-checklist.md) still works. Set `ECH_FRONTAGE_REVIEW` to the key, add `ECH_FREE_PLAY_OPPONENT=1` for the last three rows and run `cargo run --locked -p ech_app -- --scenario=free-play --faction=a`. Use `--faction=b` for **A leads · play B**. For an unscripted game use a fresh shell without those variables, or return to the ordinary Free Play entry.

### Transfer the independent Division

1. Start **Milan · first split**. Open **Independent Commands**, select **A 3rd Infantry Division** and right-click the **A Army 1** portrait on the shelf. The [destination list](images/operational-ai-v2.1/milan-transfer-destinations.png) uses the ordinary eligibility checks. Both existing Corps are eligible. Creating another Corps needs at least two eligible formations. **Transfer to…** and drag-and-drop also use the assignment review.
2. Choose **A Corps 1**. Read the [consequences](images/operational-ai-v2.1/milan-transfer-review.png). Cancel once and check the unchanged roster. Repeat and confirm.
3. [Check membership](images/operational-ai-v2.1/milan-transfer-confirmed.png). Corps 1 now commands 22 Battalions, up from 13. Army 1 commands 34, up from 25. Its attack still has the original 25. **Join operation** is a separate action when admissible. Existing queues, engagements, HQs and administrative parents stay in place.

### Read a stopped operation

**Operations** separates continuing combat or movement, partial execution, recovery, waiting, blocking and completion. Compare the target count with Corps rows, the routes and first affected coordinates, combat links, reserves, supply and the current command roster. A completed order can subsequently lose ground. **Plan controls** and **Reserves** open the existing command tools. The reserve controls belong to the owner. Defensive participants can open their battles even without an offensive plan.

* **No progress** on the shelf and OOB uses the existing seven samples over 48 ticks. It can take time to appear again after load. Inspect the route before changing orders. If a friendly stack fills the approach, move eligible units clear or give another legal order. A failed contact still needs explicit reactivation.
* **Recovering** can require more organisation, connected supply or additional eligible participants. Check the local reserve and manual commitments. A command transfer alone cannot restart an offensive. In the supply regression, exhaustion at tick 2,592 left 25 low units. Restoring production brought stocks back to 3,000 by tick 3,456.
* **Partial** identifies a Corps that can continue while another is interrupted or missing. **Waiting** can mean a projection is pending. Historical lines are labelled as such. Let the update finish, then check the current primary and sector gaps before resuming. Separate pockets require separate orders. The original objectives and exploitation depth still apply.

### What changed in authority

A healthy Division withdrawn from an operation could still supply ready power to its former command. The new regression failed on V2 with **Executing** where **Culminated** was required. Readiness now excludes removed participants and lost operational membership. Only admitted, eligible participants count when deciding whether all have failed. Original admitted power, failed contacts and the recovery timer remain authoritative. No blanket retry or new containment command was added.

The active Milan transfer regression also runs with the Division already under manual pocket orders. It checks combat ownership, participant identities, the unchanged plan, restored continuation and rejection of a stale transfer after reserve designation. The confirmed split, the stalled approach and the different pocket outcomes are legal command results. Congestion and finite supply can still end an advance.

**Operations** pages all Corps and secondary components three rows at a time. Paging and highlighting reuse the retained sheet. A click checks the current selection, actor, source, generation and delegation where applicable. The accent uses the complete validated component spans even beyond the first two passive map labels. A pending presentation grants no authority. No inspector read schedules a planner, route or projection.

## Release measurements

Same Windows machine, x86-64, stable Rust 1.98.0, identical installed V3 package. The supplied PR #5 merge `1eaf16ff3d871131ce04523c88e1b1b8d1a45f46` is the parent of verified local and remote main `60cddd9d15cc7cda49c43c0c488c78f5bab86fb9`. The intervening change is a .gitignore entry. All comparisons use that main revision as V2. The original release profile ran before gameplay changes. Its Milan median / p95 was 1.823 / 6.726 ms and Rejoin was 2.467 / 8.143 ms.

For the paired run the baseline worktree received the same test harness and crate-local access to the opening helper. The new readiness regression was compiled there separately and intentionally failed. No baseline gameplay code was patched. The candidate used a separate Cargo output directory after a shared directory reused an earlier artifact. I discarded that comparison and checked the replacement binary for the new test names. No competing builds ran during the timed comparisons.

Each case makes one untimed reference pass. BLAKE3 covers the concatenated canonical digest strings of every resulting tick. Three timed replays must each finish equal to the reference. Each ends at tick 384. Milan starts at 5, Rejoin at 103, Breakthrough at 97 and the others at 1. Times include the instrumented detailed tick and exclude hashing, scenario construction and case setup. Lower median and nearest-rank p95/p99 are in milliseconds.

| Case | Timed ticks | V2 median / p95 / p99 / max | V2.1 median / p95 / p99 / max |
| --- | ---: | ---: | ---: |
| Fronts-1 | 1152 | 0.006 / 1.005 / 1.951 / 3.026 | 0.006 / 0.860 / 1.726 / 2.627 |
| Fronts-3 | 1152 | 0.450 / 5.137 / 7.349 / 8.741 | 0.380 / 4.439 / 6.660 / 7.654 |
| Fronts-5 | 1152 | 1.375 / 7.323 / 9.407 / 12.476 | 1.098 / 6.578 / 8.491 / 11.172 |
| Milan | 1140 | 1.823 / 6.310 / 8.609 / 9.282 | 1.310 / 5.780 / 8.562 / 11.921 |
| Rejoin | 846 | 2.313 / 7.690 / 13.441 / 29.708 | 2.033 / 7.991 / 19.561 / 34.046 |
| Breakthrough | 864 | 0.021 / 0.559 / 4.643 / 9.519 | 0.022 / 0.524 / 4.520 / 9.226 |
| AI-B | 1152 | 1.067 / 3.788 / 8.466 / 23.328 | 0.910 / 3.538 / 8.198 / 30.555 |
| AI-A | 1152 | 1.366 / 3.531 / 5.557 / 10.666 | 1.046 / 3.232 / 5.063 / 11.899 |

The first pair reduced median time by 28% at Milan, 12% at Rejoin and 20% with five fronts. Rejoin's p99 rose from 13.44 to 19.56 ms. The worst Milan and AI-B ticks also grew. Breakthrough's median was about one microsecond higher. Treat the tails as costs the player may still see.

### Repeatability

I repeated the profile with V2.1 first, then V2 first again. All eight trace hashes and work rows matched in every run. The table gives the median of the three reported values for each statistic in ms, V2 → V2.1. Percentage changes use unrounded tick medians. These are descriptive measurements on one machine.

| Case | Median | p95 | p99 | Max | Median change |
| --- | ---: | ---: | ---: | ---: | ---: |
| Fronts-1 | 0.006 → 0.006 | 1.005 → 0.848 | 1.948 → 1.708 | 3.026 → 2.627 | -3.4% |
| Fronts-3 | 0.444 → 0.380 | 5.137 → 4.740 | 7.158 → 6.680 | 8.741 → 8.436 | -14.3% |
| Fronts-5 | 1.369 → 1.098 | 7.526 → 6.507 | 9.407 → 8.464 | 12.107 → 10.997 | -19.8% |
| Milan | 1.823 → 1.297 | 6.310 → 5.303 | 8.609 → 7.548 | 9.703 → 9.242 | -28.8% |
| Rejoin | 2.296 → 1.694 | 7.577 → 6.777 | 13.429 → 12.345 | 29.708 → 33.131 | -26.2% |
| Breakthrough | 0.020 → 0.022 | 0.559 → 0.493 | 4.643 → 4.517 | 9.427 → 9.226 | 9.0% |
| AI-B | 1.067 → 0.859 | 3.788 → 3.448 | 8.377 → 8.041 | 23.328 → 22.314 | -19.4% |
| AI-A | 1.345 → 1.030 | 3.503 → 3.141 | 5.521 → 4.945 | 10.654 → 10.402 | -23.5% |

Median and p95 improved consistently in Milan and the five-front case. Rejoin's median improved in all three pairs. Its maximum exceeded 33 ms twice. Breakthrough's median tick is tiny and increased slightly. The evidence supports lower typical simulation costs while frame spikes remain possible.

<details>
<summary>Additional pairs, median / p95 / p99 / maximum in ms, V2 → V2.1</summary>

| Case | Second pair | Third pair |
| --- | --- | --- |
| Fronts-1 | 0.006 / 1.003 / 1.944 / 2.988 → 0.006 / 0.843 / 1.702 / 2.556 | 0.006 / 1.013 / 1.948 / 3.919 → 0.006 / 0.848 / 1.708 / 2.697 |
| Fronts-3 | 0.444 / 5.127 / 7.142 / 10.152 → 0.381 / 4.793 / 6.828 / 12.618 | 0.443 / 5.141 / 7.158 / 8.499 → 0.380 / 4.740 / 6.680 / 8.436 |
| Fronts-5 | 1.369 / 7.526 / 9.263 / 12.107 → 1.089 / 6.393 / 8.343 / 10.921 | 1.364 / 7.698 / 9.540 / 12.101 → 1.098 / 6.507 / 8.464 / 10.997 |
| Milan | 1.819 / 6.235 / 8.563 / 9.703 → 1.292 / 5.303 / 7.404 / 8.462 | 1.823 / 6.407 / 8.812 / 10.349 → 1.297 / 5.261 / 7.548 / 9.242 |
| Rejoin | 2.296 / 7.577 / 13.429 / 28.245 → 1.624 / 6.657 / 12.162 / 26.654 | 2.274 / 7.429 / 13.152 / 29.804 → 1.694 / 6.777 / 12.345 / 33.131 |
| Breakthrough | 0.020 / 0.570 / 4.650 / 9.427 → 0.022 / 0.493 / 4.517 / 9.277 | 0.020 / 0.544 / 4.623 / 9.335 → 0.020 / 0.490 / 4.458 / 9.019 |
| AI-B | 1.064 / 3.788 / 8.377 / 23.114 → 0.859 / 3.448 / 8.041 / 22.297 | 1.084 / 3.757 / 8.367 / 25.973 → 0.858 / 3.373 / 8.012 / 22.314 |
| AI-A | 1.345 / 3.503 / 5.473 / 10.486 → 1.024 / 3.135 / 4.869 / 10.402 | 1.338 / 3.500 / 5.521 / 10.654 → 1.030 / 3.141 / 4.945 / 10.157 |

</details>

### Active work and traces

The scaling cases issue one, three or five concurrent A offensives in one existing Free Play world, with the same B counter-advance each time. All three produced 32 battle ticks. The first case goes quiet for much of the run. The five-front case had 245 ticks with pockets. These are different loads on the same roster, so per-front costs cannot be extrapolated to larger armies. The AI letter identifies the computer country.

All columns below matched V2 exactly for one replay. Control counts are changes in the control revision. Searches count movement searches and visited nodes. Offensive requests and reused proposals are separate counters.

| Case | Battle ticks / control changes | Topology rebuilds / splits / merges | Searches / nodes | Offensive paths / reused | Offensive reviews / equal inputs | Defence reviews / routes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Fronts-1 | 32 / 1 | 1 / 0 / 0 | 218 / 3865 | 218 / 0 | 111 / 60 | 70 / 0 |
| Fronts-3 | 32 / 21 | 40 / 0 / 0 | 1245 / 19485 | 1238 / 56 | 415 / 99 | 430 / 0 |
| Fronts-5 | 32 / 35 | 83 / 2 / 0 | 1767 / 28801 | 1755 / 90 | 707 / 80 | 751 / 3 |
| Milan | 135 / 34 | 98 / 2 / 0 | 975 / 15147 | 1006 / 55 | 538 / 203 | 485 / 0 |
| Rejoin | 167 / 24 | 72 / 1 / 1 | 649 / 34720 | 683 / 86 | 563 / 314 | 460 / 0 |
| Breakthrough | 32 / 1 | 1 / 0 / 0 | 179 / 11826 | 0 / 0 | 0 / 0 | 62 / 174 |
| AI-B | 112 / 19 | 53 / 0 / 0 | 906 / 41279 | 852 / 163 | 326 / 110 | 462 / 71 |
| AI-A | 202 / 18 | 50 / 0 / 0 | 899 / 19382 | 850 / 12 | 361 / 63 | 535 / 13 |

<details>
<summary>Matching BLAKE3 traces for all eight cases</summary>

```text
Fronts-1 b51dc2f0955e5c1d4ec4bab033f7ad2ee5087d9424fd87bc0c7b76aea59e731b
Fronts-3 d6f7f67465a2f1cc24860fccc4e1fcb61c79141659b3fe04819e7370de895bf5
Fronts-5 0581b4fffa75eb62110c313b4afa0e1ae7899a0aecaaed9e93c6d708caddedd8
Milan 1bc2019c4bd0b387e4a128fb49674999d6c640a8e4fb67b8a113e75d20cc9251
Rejoin 7f3e1df0df2a11d635d1045dd9d7275009a54a21ab692f8ef73b611ab07cb11b
Breakthrough 14f6f91cd5b7ca23e0cef3c43e4fdb52b344ed1e9655ea9623a5647b26d58a00
AI-B 6665059398436f480738cd2cf79c0a93bd288a7eedf107e7710a92a081ef548d
AI-A 20b0466a428c10bc89e9fc3e78d2ff5786c77b9776e11668dad7104f937f5224
```
</details>

### Where the time went

Mean microseconds per tick including ticks with no work, V2 → V2.1. The timers subtract nested stages. Other stages and uninstrumented overhead are omitted.

| Case | Offensive | Defence | Topology | Movement |
| --- | ---: | ---: | ---: | ---: |
| Fronts-1 | 98.7 → 82.7 | 66.2 → 56.7 | 3.7 → 3.8 | 7.5 → 2.6 |
| Fronts-3 | 490.8 → 409.8 | 376.7 → 324.0 | 154.2 → 151.1 | 62.2 → 17.9 |
| Fronts-5 | 719.4 → 597.9 | 642.5 → 544.1 | 290.0 → 296.8 | 106.6 → 34.2 |
| Milan | 812.7 → 630.5 | 513.6 → 448.2 | 264.6 → 298.3 | 66.1 → 29.5 |
| Rejoin | 1146.9 → 1014.0 | 879.6 → 855.3 | 338.8 → 447.9 | 262.9 → 253.4 |
| Breakthrough | 0.1 → 0.1 | 100.2 → 91.3 | 3.5 → 3.6 | 67.1 → 64.9 |
| AI-B | 338.4 → 272.0 | 438.4 → 406.4 | 73.5 → 76.2 | 32.8 → 15.4 |
| AI-A | 518.5 → 407.8 | 500.4 → 432.2 | 72.6 → 71.6 | 54.8 → 22.1 |

* An unchanged input still needs validation. Milan had 203 of these reviews and Rejoin 314. Full plan and execution copies now wait for an actual change. Pre- and post-command snapshots share the invariant lane neighbourhood within one pass and independently read all mutable facts.
* Reserve wakeups test the affected points against exact staging and outstanding route membership. A regression compares the old full set across the full test map, boundaries and reprojections. Defensive watches only update changed coordinate memberships. A work counter checks zero writes for equal registrations and bounds changes to the difference.
* Topology, path and planner counts stayed the same. The data did not establish that any particular topology rebuild or search could safely be skipped. Rejoin visits 34,720 movement nodes, and a long topology update can dominate a frame. No speculative projection, broadened path reuse or timer-based throttle was introduced.
* The inspector separates the retained observations from paging and map emphasis. Shelf status reads plan headers and sampled history. Neither camera motion nor clicking through the rows runs a solver. In a separate debug measurement with 20,000 units, idle, scrolling and selection each caused zero tree and summary rebuilds. Twenty quiet ticks caused 20 summary updates and zero tree rebuilds. Filtering still took 15.74 ms median and 20.44 ms p95, and expansion took 11.50 / 12.45 ms. Drop review took 17.75 / 20.00 µs. These are UI workload measurements in debug mode.

### Other benchmarks and memory

Median of three reported medians and median of three p95 values, in microseconds. The legacy playable benchmark ran 600 ticks per repeat. All three 601-entry authority files matched byte for byte, including Hold. Checkpoint reload, repeated work and continuation passed. All 18 final authority digests per intelligence benchmark matched across versions.

| Case | V2 median / p95 | V2.1 median / p95 |
| --- | ---: | ---: |
| Uncommanded | 6.40 / 899.2 | 6.40 / 769.4 |
| Hold | 185.2 / 2,718.9 | 164.6 / 2,752.6 |
| Capture and hold | 10.1 / 170.5 | 10.25 / 138.1 |
| Army attack, baseline | 39.0 / 1,444.2 | 48.8 / 1,358.3 |
| Army attack, intelligence | 70.1 / 1,520.9 | 68.5 / 1,257.3 |
| 2,000 commands, 20,000 units, intelligence settled | 19.7 / 21.4 | 19.5 / 25.6 |
| Same hierarchy, one move | 48.6 / 161.4 | 46.9 / 154.0 |

Peak process working set in MiB, sampled with Windows `PeakWorkingSet64` every 20 ms. Short-lived peaks can be missed. This includes the executable, harness and map. It gives no evidence of a material memory saving and does not measure GPU memory.

| Process | V2 | V2.1 |
| --- | ---: | ---: |
| Stage profile | 31.59 | 31.88 |
| V3 playable | 45.04 | 45.56 |
| Intelligence baseline | 72.43 | 72.38 |
| Intelligence | 90.70 | 91.07 |

### Native release frames

The room benchmark warms up for five seconds, then captures four 60-frame segments per run. These are Windows FIFO, 1920 × 1080, scale 1. Each triplet is median / p95 / p99 in ms. With 60 samples, nearest-rank p99 equals the maximum. Intervals measure the application loop. Schedule time covers First to Last in the main world. Neither measures actual scanout, GPU time or input latency. Speed 4 advances a variable number of ticks as wall time accumulates, so the paired timing comparison for identical simulation work is the headless profile above.

| Scene | V2 interval | V2.1 interval | Schedule V2 → V2.1 | Ticks V2 → V2.1 |
| --- | ---: | ---: | ---: | ---: |
| manual · paused | 6.21 / 6.93 / 7.07 | 4.95 / 11.70 / 12.09 | 3.05 / 5.13 / 6.41 → 3.33 / 4.08 / 4.39 | 0 → 0 |
| manual · pan | 6.22 / 6.73 / 6.85 | 5.32 / 12.47 / 16.46 | 2.80 / 3.73 / 4.21 → 3.75 / 4.84 / 5.99 | 0 → 0 |
| manual · OOB search | 6.23 / 7.19 / 7.33 | 4.91 / 11.59 / 16.35 | 3.23 / 4.19 / 4.83 → 3.70 / 4.48 / 6.49 | 0 → 0 |
| manual · speed 4 | 6.22 / 6.67 / 7.14 | 5.01 / 11.76 / 12.12 | 2.88 / 4.03 / 6.36 → 3.55 / 4.24 / 5.91 | 11 → 12 |
| milan · paused | 6.22 / 12.19 / 12.44 | 6.20 / 7.13 / 7.36 | 3.43 / 4.43 / 4.79 → 4.89 / 5.86 / 6.46 | 0 → 0 |
| milan · pan | 6.20 / 11.19 / 12.45 | 6.39 / 9.36 / 10.80 | 3.55 / 5.12 / 5.47 → 5.30 / 7.47 / 8.61 | 0 → 0 |
| milan · OOB search | 6.14 / 7.22 / 8.31 | 6.21 / 7.31 / 9.30 | 3.49 / 4.60 / 5.93 → 4.87 / 6.10 / 6.53 | 0 → 0 |
| milan · speed 4 | 6.09 / 16.53 / 22.16 | 6.13 / 14.99 / 18.26 | 4.77 / 15.14 / 18.44 → 5.16 / 12.36 / 16.77 | 15 → 14 |

<details>
<summary>Repeat with V2.1 measured first</summary>

| Scene | V2 interval | V2.1 interval | Schedule V2 → V2.1 | Ticks V2 → V2.1 |
| --- | ---: | ---: | ---: | ---: |
| manual · paused | 6.11 / 11.38 / 11.92 | 6.22 / 6.90 / 7.11 | 4.47 / 5.45 / 6.42 → 3.51 / 4.30 / 4.74 | 0 → 0 |
| manual · pan | 7.87 / 16.24 / 16.75 | 6.16 / 7.46 / 8.43 | 4.99 / 5.99 / 7.14 → 4.02 / 5.28 / 5.84 | 0 → 0 |
| manual · OOB search | 6.12 / 7.37 / 25.67 | 6.25 / 7.94 / 9.48 | 3.87 / 4.67 / 5.46 → 4.44 / 5.94 / 7.12 | 0 → 0 |
| manual · speed 4 | 6.30 / 7.42 / 8.14 | 9.66 / 12.89 / 14.15 | 4.30 / 6.10 / 6.56 → 8.22 / 10.69 / 12.30 | 12 → 18 |
| milan · paused | 6.28 / 6.81 / 8.42 | 6.18 / 7.63 / 7.75 | 3.45 / 5.00 / 6.46 → 3.70 / 4.81 / 5.27 | 0 → 0 |
| milan · pan | 6.21 / 7.29 / 10.00 | 6.16 / 7.87 / 9.27 | 4.02 / 5.27 / 8.96 → 4.03 / 5.19 / 5.43 | 0 → 0 |
| milan · OOB search | 6.20 / 7.18 / 7.75 | 6.17 / 7.79 / 9.19 | 3.81 / 5.06 / 5.76 → 4.45 / 6.40 / 6.63 | 0 → 0 |
| milan · speed 4 | 5.62 / 14.44 / 16.08 | 5.53 / 13.70 / 16.04 | 4.08 / 11.72 / 14.35 → 4.25 / 11.01 / 14.66 | 12 → 12 |

</details>

Milan at speed 4 reduced the frame interval p95 in both pairs, from 16.53 to 14.99 ms and from 14.44 to 13.70 ms. Manual speed 4 went the other way, from 6.67 to 11.76 ms and from 7.42 to 12.89 ms. Its second V2.1 sample advanced 18 ticks versus 12. OOB search also had higher schedule medians in both scenes in both pairs. The short samples and different tick counts limit attribution. There is no evidence of a general frame rate or low-spec hardware guarantee.

## Verification commands

Windows PowerShell at `E:\Project-Echelon`. Use the installed package and cached locked dependencies. Logs were redirected to files under the isolated root. The test worktrees, builds and native captures used `target/v21`. The playtest, normal target, saves and layout files were left alone.

```powershell
$root='E:/Project-Echelon/target/v21'
$env:CARGO_TARGET_DIR="$root/build"
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:CARGO_NET_OFFLINE='true'
New-Item -ItemType Directory -Force -Path $env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_TEST_ARTIFACT_DIRECTORY | Out-Null
cargo fmt --all
if($LASTEXITCODE){exit $LASTEXITCODE}
rustfmt --edition 2024 crates/ech_sim/src/state/offensive_reserve_tests.rs
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
if($LASTEXITCODE){exit $LASTEXITCODE}
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo build --locked --offline -p ech_app
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo test -p ech_app -- --include-ignored --test-threads=1 operational_ui::dossier review_browser gameplay_review_pauses_every_opening army_sectors
cargo test -p ech_sim --lib -- withdrawn_healthy_division defensive_watch_updates reserve_point_wake
cargo test -p ech_sim --test command_reinforcement free_play_milan_ -- --ignored --nocapture --test-threads=1
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
$env:CARGO_TARGET_DIR="$root/candidate"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName
cargo test --release --locked --offline -p ech_sim --test autonomous_opponent -- --ignored --nocapture --test-threads=1
```

* Formatting passed, including a direct check of 39 files loaded with `include!`. Workspace check and strict all-feature Clippy passed. Both release builds emitted the same 31 warnings, chiefly unused debug probe helpers. The ordinary suite passed 1,803 tests with 86 opt-ins. Macro and overview passed 32 and 22. The Operations, sector and review filter passed 20. The three focused simulation checks and four Milan runs passed.
* Map contracts, the V2 grid and external V3 validation passed. There are 2,230 cells, 16 parents and 247 canonical river edges. The existing 66 unresolved candidate sides remain. Mandatory Po topology passed. No map data was regenerated.
* All 75 opt-in parent tests passed. The general run covered 62, then one peacetime supply test ran separately because the campaign filter also matches its name. Five UI measurements, six release campaign tests and two release profiles account for the rest. The other 11 ignored names are subprocess workers for the corresponding parent tests. Counts exclude child summaries, focused repeats and benchmark reruns. Integration coverage includes legacy digests, hierarchy and battle group continuation, loans, V3 crossings, defensive lines, logistics, sustainability and manual queue protection.
* Six release opponent tests passed. They covered both players, manual inactivity, a pending handoff and temporary loan through takeover, and a fresh-process replay. The optional real V1 battle sample used was `Opponent B 10028.echsave`. Omit the environment assignment on a machine without that local artifact. The save suite exercised older envelopes, V10 manual and V11 AI. The compatibility assertion concerns restored state and deterministic continuation with the current engine.
* The two 2,880-tick campaigns ran to day 30. The early attack had 230 AI reviews and eight submissions. The delayed counterattack had 123 and 13. Both peaked at one submission per tick and zero backlog. In the delayed campaign, A initiated 18 attacks and lost 3,897 personnel. B initiated one and lost 7,659. The two branches at 226 chose Corps 20050 and 20051 respectively. The early campaign took 0.104 / 3.174 ms per tick at median / p95 and the delayed one took 0.102 / 2.900 ms.
* The independent Milan reload and the native stalled start both reached `74a66947246678d16a26e8a9b536062136e3b451d50125e92c03f9d4edf2dfa8` at tick 384. Live battle reload and takeover passed for AI B at 137 and AI A at 88. Their reload digests match the [V2 records](operational-ai-v2-verification.md).

### Benchmark commands

The base worktree at `$root/base` used the same installed package copied into its ignored output directory. The original executable was copied to `$root/before.exe` before switching builds. Run the following initial profile on unmodified V2. For a new comparison give the baseline and candidate separate target directories. The paths shown reproduce the measured runs. The initial profile command assumes the working directory is still at the baseline revision.

```powershell
$env:CARGO_TARGET_DIR="$root/build"
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_stage_profile -- --ignored --nocapture --test-threads=1
cargo build --release --locked --offline --manifest-path "$root/base/Cargo.toml" -p ech_app -p ech_sim --bins --examples
Copy-Item -LiteralPath "$root/build/release/ech_app.exe" -Destination "$root/before.exe"
```

For matching test instrumentation, copy only `crates/ech_sim/src/state/frontage_profile.rs` and `crates/ech_sim/src/free_play/intelligence_demo.rs` from this branch into the disposable baseline worktree. Its only production difference for the measurement is the helper's crate visibility. The withdrawal regression was run there with the branch’s `state/offensive_execution/amendment/tests.rs` and `& "$root/profile-before.exe" withdrawn_healthy_division_does_not_supply_ready_power --nocapture`. The candidate needs no source copies.

```powershell
$manifest="$root/base/Cargo.toml"
cargo test --release --locked --offline --manifest-path $manifest -p ech_sim --lib --no-run
$env:CARGO_TARGET_DIR="$root/candidate"
cargo test --release --locked --offline -p ech_sim --lib --test autonomous_opponent --no-run
cargo build --release --locked --offline -p ech_sim --example v3_playable_benchmark --example intelligence_baseline --example intelligence_benchmark
$env:CARGO_TARGET_DIR="$root/build"
cargo build --release --locked --offline -p ech_app
Copy-Item -LiteralPath "$root/build/release/ech_app.exe" -Destination "$root/after.exe"
```

Copy the test executables printed by Cargo to `profile-before.exe` and `profile-after.exe` under the isolated root. For the second and third runs the rebuilt candidate was named `profile-current.exe`. Verify that only the candidate lists the watch and reserve regression tests. Wait for builds to finish. These are the executable invocations, omitting the Windows process memory sampler and log redirection. Each phase used its own example binaries.

```powershell
foreach ($phase in 'before','after') {
    $out=if ($phase -eq 'before') {"$root/build"} else {"$root/candidate"}
    & "$root/profile-$phase.exe" free_play_frontage_ --ignored --nocapture --test-threads=1
    & "$out/release/examples/v3_playable_benchmark.exe" --ticks=600 --repeats=3 "--output=$root/active-$phase"
    foreach ($bench in 'intelligence_baseline','intelligence_benchmark') {
        & "$out/release/examples/$bench.exe" "$root/$bench-$phase.json"
    }
}
foreach ($exe in 'profile-current','profile-before','profile-before','profile-current') {
    & "$root/$exe.exe" free_play_frontage_ --ignored --nocapture --test-threads=1
}
```

### Native acceptance

The native images are P6 RGB frames from Bevy converted losslessly to PNG. No renderer images were generated or composited externally. They show the 1920 × 1080 layout at scale 1. The browser probe presses rendered widgets. Other probes use framework pointer events, sampled strokes, selection, clock and save adapters. These checks do not establish physical input, all DPI settings or other GPUs. At high scale the inspector can require scrolling and dense map counters can still obscure one another.

All 23 probes in the acceptance matrix exited successfully. The transfer probe waits for the confirmation screenshot to finish writing after an earlier capture missed that frame. Seven were repeated after the shelf and recovery copy changes. The [Army creation review](images/operational-ai-v2.1/03-army-review.png), right-click, Escape, missed drop, tray to Army, OOB row and portrait drops, keyboard review, stale confirmation, manual Corps, transfer, detach and rejoin all passed. The parent stayed available through sibling selection and collapse. Both country reinforcement runs produced identical digests on reload. The pending handoff was saved, reloaded and cancelled.

In a fresh shell, repeat the verification environment above through the directory setup. The runner below uses the exact switches with a separate save, preferences and capture directory for each case. Use a new prefix on a repeat. The initial executable was copied from the debug build. The release timing pass used the two release executables and no input capture probes.

<details>
<summary>PowerShell native launch matrix</summary>

```powershell
$prefix='final'
$cases=@('browser','continued','transfer','stalled','breakthrough','approach','relief','reduction','rejoin','merged','coordination','coordination-b','choice','counter','recapture','takeover-a','takeover-b','pending','shelf','assignment','army','manual','corps')
Copy-Item -LiteralPath "$root/build/debug/ech_app.exe" -Destination "$root/$prefix.exe"
$env:ECH_STRATEGIC_WIDTH='1920'
foreach ($test in $cases) {
    $name="$prefix-$test"
    $env:ECH_SAVE_DIRECTORY="$root/$name-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
    $path="$root/$name"
    New-Item -ItemType Directory -Force -Path $path,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $env:ECH_REVIEW_BROWSER_CAPTURE=if($test -eq 'browser'){$path}else{$null}
    $env:ECH_INTERFACE_CAPTURE=if($test -in 'assignment','shelf'){$path}else{$null}
    $env:ECH_REINFORCEMENT_CAPTURE=if($test -notin 'browser','shelf','assignment'){$path}else{$null}
    $env:ECH_ASSIGNMENT_ROUTE=if($test -eq 'assignment'){'1'}else{$null}
    $env:ECH_SHELF_ROUTE=if($test -eq 'shelf'){'1'}else{$null}
    $env:ECH_FRONTAGE_REVIEW=if($test -eq 'coordination-b'){'coordination'}elseif($test -eq 'transfer'){'milan'}elseif($test -in 'shelf','assignment','pending','browser','takeover-a','takeover-b','manual','army','corps'){$null}else{$test}
    $env:ECH_MILAN_TRANSFER_REVIEW=if($test -eq 'transfer'){'1'}else{$null}
    $env:ECH_OPPONENT_ROUTE=if($test -in 'takeover-a','takeover-b'){'1'}else{$null}
    $env:ECH_OPPONENT_RELOAD=$env:ECH_OPPONENT_ROUTE
    $env:ECH_FREE_PLAY_OPPONENT=if($test -in 'coordination','coordination-b','choice','counter','recapture','takeover-a','takeover-b'){'1'}else{$null}
    $env:ECH_MILAN_ROUTE=if($test -eq 'army'){'1'}else{$null}
    $env:ECH_REINFORCEMENT_CORPS_FIRST=if($test -eq 'corps'){'1'}else{$null}
    $env:ECH_HANDOFF_ROUTE=if($test -eq 'pending'){'1'}else{$null}
    $env:ECH_HANDOFF_PENDING=$env:ECH_HANDOFF_ROUTE
    $side=if($test -in 'coordination-b','takeover-b','corps'){'B'}else{'A'}
    $env:ECH_REINFORCEMENT_COUNTRY=$side
    $env:ECH_FREE_PLAY_SIDE=$side
    $gameArgs=@('--scenario=free-play',"--faction=$side")
    if($test -eq 'browser'){$gameArgs=@()}
    & "$root/$prefix.exe" @gameArgs *> "$root/$name.log"
    $code=$LASTEXITCODE
    "$name exit=$code" | Tee-Object -FilePath "$root/$prefix-results.txt" -Append
    if ($code) {Get-Content "$root/$name.log" -Tail 10}
}
```

For the refreshed screenshots repeat with `$prefix='refresh'` and `$cases=@('stalled','continued','transfer','breakthrough','coordination-b','merged','army')`. Start another fresh PowerShell session for timing. Use the same isolated environment and run the following loop for `before`, then `after`. The repeat used reversed order with `frames-$phase-repeat-$activity` as its directory name.

```powershell
$phase='before'
$env:ECH_TIMING_AUTOSTART='1'
$env:ECH_ROOM_BENCH='1'
$env:ECH_STRATEGIC_WIDTH='1920'
foreach($activity in 'manual','milan'){
    if(Get-Process -Name cargo,rustc -ErrorAction SilentlyContinue) {throw 'Competing builds'}
    $name="frames-$phase-$activity"
    $env:ECH_FRONTAGE_REVIEW=if($activity -eq 'milan'){'milan'}else{$null}
    $env:ECH_TIMING_CAPTURE="$root/$name"
    $env:ECH_SAVE_DIRECTORY="$root/$name-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
    New-Item -ItemType Directory -Force -Path $env:ECH_TIMING_CAPTURE,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    & "$root/$phase.exe" --scenario=free-play *> "$root/$name.log"
    Get-Content "$root/$name.log" -Tail 6
    if($LASTEXITCODE){exit $LASTEXITCODE}
}
```
</details>

## Review and delivery

Two specialists ran parallel read-only audits, then worked in separate detached worktrees. Both were explicitly launched as `gpt-6.2-sol` with high reasoning. The model catalogue and accepted launch settings were available. No fallback was reported. The runtime provided no separate way to verify the model serving each request. There was no nested delegation.

* The simulation specialist reproduced the withdrawn-participant defect, corrected readiness and defensive watches, and added active Milan transfer tests. Independent integration review found the third-component highlight limit and the misleading partial status during pending projection.
* The UI specialist built the paged Operations inspector, contextual controls and native transfer and paging probes. Independent integration review caught the reserve-owner link and missing defence-only battle navigation.
* The lead integrated the changes, addressed those findings, implemented review starts, shelf and OOB status, planner and reserve improvements, profiling and replay checks, and ran the native and workspace acceptance suites. The development branch is separate from main.

## Changed files

The complete branch diff from `60cddd9` contains 48 files. Run `git diff --name-only 60cddd9..HEAD` to check the manifest.

<details>
<summary>Source, documentation and native screenshots</summary>

```text
README.md
crates/ech_app/src/command_cards/model.rs
crates/ech_app/src/frontline/army_sectors.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/milan.rs
crates/ech_app/src/offensive.rs
crates/ech_app/src/operational_ui/dossier.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/operational_ui/dossier/responsibility.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_app/src/toolbar.rs
crates/ech_app/src/toolbar/room.rs
crates/ech_sim/src/diagnostics.rs
crates/ech_sim/src/free_play/intelligence_demo.rs
crates/ech_sim/src/state/defensive.rs
crates/ech_sim/src/state/frontage_profile.rs
crates/ech_sim/src/state/offensive_execution.rs
crates/ech_sim/src/state/offensive_execution/amendment/tests.rs
crates/ech_sim/src/state/offensive_planner.rs
crates/ech_sim/src/state/offensive_reorganisation.rs
crates/ech_sim/src/state/offensive_reserve_tests.rs
crates/ech_sim/src/state/offensive_reserves.rs
crates/ech_sim/src/state/progress/history.rs
crates/ech_sim/tests/command_reinforcement/split.rs
docs/architecture.md
docs/images/operational-ai-v2.1/03-army-review.png
docs/images/operational-ai-v2.1/breakthrough.png
docs/images/operational-ai-v2.1/choice.png
docs/images/operational-ai-v2.1/continued-inspected-corps.png
docs/images/operational-ai-v2.1/continued-responsibility-page-two.png
docs/images/operational-ai-v2.1/coordination-as-b.png
docs/images/operational-ai-v2.1/counter.png
docs/images/operational-ai-v2.1/merged.png
docs/images/operational-ai-v2.1/milan-transfer-confirmed.png
docs/images/operational-ai-v2.1/milan-transfer-destinations.png
docs/images/operational-ai-v2.1/milan-transfer-review.png
docs/images/operational-ai-v2.1/milan.png
docs/images/operational-ai-v2.1/recapture.png
docs/images/operational-ai-v2.1/reduction.png
docs/images/operational-ai-v2.1/reviews.png
docs/images/operational-ai-v2.1/stalled.png
docs/operational-ai-v2-dynamic-frontlines.md
docs/operational-ai-v2-player-checklist.md
docs/operational-ai-v2.1-stabilisation.md
```
</details>
