# Project Echelon · Operational AI V2 verification

15 December 2026 · Windows native · Rust 1.98.0 (88d9e12ae), Cargo 1.98.0 (797e8a9bc). [Play the examples](operational-ai-v2-player-checklist.md) · [Rules and limits](operational-ai-v2-dynamic-frontlines.md)

## Baseline and route

Both local and remote main were `40b88db0e1948129f62b2e2e4642ff36bd773e1d`, the merge of PR 4. The supplied local V1 tip `186723bb12312f1b7c1b1cdd64086a2c9f5eafaa` was already an ancestor. Both trees were `0467a8f0cbc3535b3527f86d1328c095514efe4f`. The old remote branch was absent. The branch counts against local V1 were 1 and 0. There was no V1 integration left to perform. Work started on `Operational-AI-V2-Dynamic-Frontlines` at clean main. The build archives, capture directories, test saves and subtask copies are under `target/operational-ai-v2`. No change to imported terrain, other scenarios, user saves or preferences is required.

The original V1 executable was built and retained as `build/debug/baseline.exe` before the changes. The live route creates an Army and an actual line and objective, sets posture and reserve, executes, pauses and resumes and lets the simulation run. The new command-only shortcut produces the same V2 tick-102 and day-four digests as the manual-command reproduction. All before and after images below are 1920 × 1080 native frames. The screenshot probe uses Bevy pointer events, control selection and tick adapters. It writes P6 RGB frames, converted losslessly to PNG with the Windows bitmap encoder. These runs establish rendering and framework interaction. They do not establish physical mouse, display scanout, other graphics drivers or every DPI and panel layout.

| Native evidence | Observation |
| --- | --- |
| [V1 at 112](images/operational-ai-v2/before-112.png) · [V2 at 112](images/operational-ai-v2/after-112.png) | Same opening after the tick-102 split. |
| [V1 at 384](images/operational-ai-v2/before-384.png) · [V2 at 384](images/operational-ai-v2/after-384.png) | Old unsupported scopes versus a live order with capacity and failed-contact evidence. |
| [Split and inspector](images/operational-ai-v2/split.png) · [pocket focus](images/operational-ai-v2/pocket.png) · [Corps focus](images/operational-ai-v2/corps.png) | Three views of one frozen state. No new command or digest change. |
| [Two pockets](images/operational-ai-v2/continued.png) · [A clears the first](images/operational-ai-v2/reduction.png) · [B reconnects it](images/operational-ai-v2/merged.png) | Separate continuations from the same opening. |
| [Approach](images/operational-ai-v2/approach.png) · [breakthrough](images/operational-ai-v2/breakthrough.png) | Watch the change in severity and actual reinforcement demand. |
| [V1 renewed operation](images/operational-ai-v2/before-ai.png) · [B regroups](images/operational-ai-v2/regroup.png) · [B leads](images/operational-ai-v2/lead-b.png) · [A leads](images/operational-ai-v2/lead-a.png) | Comparable AI operations. The V2 survey changes their location and timing. |
| [A battle](images/operational-ai-v2/contact.png) · [B commits reserve](images/operational-ai-v2/reserve.png) · [B failed contacts](images/operational-ai-v2/failed.png) · [A third launch](images/operational-ai-v2/third.png) | Actual divergent outcomes in the two openings. |
| [A waits](images/operational-ai-v2/choice.png) · [A counterattacks](images/operational-ai-v2/counter.png) · [B protects remaining ground](images/operational-ai-v2/recapture.png) | At the same tick 226 B chooses a different lead and target. By 258 a previously completed objective has lost ground. |

## Acceptance record

| Check | Evidence |
| --- | --- |
| A–C, G | The first regression failed with `MultiComponent` instead of `Complete`. At tick 101 both runs had 159 participant steps, 13 control-changing ticks and 12 child reprojections. At 102 Army source 1 had generation 14, open 1 and closed 2. Child sources 2 and 3 had generations 6 and 10. V1 gave both no primary, zero orders and `SourceUnresolved(NoConnectedBoundaryPath)`. V2 gave them 9 and 16 edges, active execution and 17 orders. Both ordinary battles opened at 92 and 95 continued. Three and one attackers respectively advanced after defender retreats. |
| D, K | At 384 V1 had 159 steps, 3 battles, 13 control-changing ticks, no objective cells and no live Corps lanes. V2 had 261 steps, 5 battles, 33 control-changing ticks, generation 34 with 51 + 10 + 6 edges, 1/4 held, two capacity blocks and a failed contact. A 25-element distinct roster equals the original admission. No pocket target was inherited. With factories idle all 25 had low supply at 2,592. Ordinary production brought stock back to 3,000 at 3,456. |
| E, L, M | Human A vs AI B, contact 137, regroup 183, revision 215, lead 223, launch 225. Human B vs AI A, contact 88, regroup 231, revision 263, lead 271, launch 273. At 295 each has one holding Corps and one advancing with movement and combat. Across 384 ticks B recorded 267 Battalion steps, 112 combat ticks, 3 initiated attacks, 7 combat advances and 19 captures. A recorded 376, 202, 9, 15 and 18 respectively. Neither country had a rejected submission. |
| F, H | The closed ring encloses B-controlled territory. A's independent Division clears the first pocket by 175. With B instead issuing eight admitted advances, the link changes at 196 and generation 35 merges component 2 into 1 at 197. Component 3 survives. The separate reduced-width synthetic test starts with vacant hostile territory and walks an independent Battalion through a 10 → 6 → absent sequence. It checks exclusion cleanup and exact unchanged Corps sectors. |
| I | A second synthetic run advances onto the east map limit after the split. The open secondary lacks both required anchors. Both Corps pause while the original objective, rosters and retained scopes survive. Twenty ticks later there are still no unsafe orders. No test command fabricates a capture or combat outcome. |
| J | Real V3 Division 110 against the advance of 210. First concentration 125, Serious at 127 with 40 against 20, B takes (0,−2) at 165, a reinforcement responds at 166, Critical at 172 and arrival at 192. Distinct tests protect manual overrides, player reserves, remaining donor coverage, fallback permissions and quiet intervals. |
| N | Four days of Manual left all positions unchanged and created no plans, battles, national or local controllers. Legacy encounter, hierarchy, map, river, personnel, deployment and supply regressions passed. The native V2 terrain scenario passed close, overview, breakdown, terrain-only and restored close views with unchanged authority. |
| O–Q | See the checkpoints below. The transfer test retains pending ownership and a temporary loan through reload and takeover. Native pending save/reload and cancellation, shelf collapse, sibling selection, assignment and delegated commander probes passed. V3 hierarchy and transfer tests preserve pre-existing lanes and require explicit re-admission. |
| R | Two opposed 2,880-tick runs reached 30 days. The day-one player attack produced 1,467 active battle ticks, 249 AI steps and 9 AI captures. A initiated all battles in this run. A/B losses were 8,226 / 8,235. Each produced 72,000 supply. B retained three failed contacts and 3/5 held. The second run below demonstrates both sides initiating. |
| S, T | Full suite, opt-in evidence, stage timings, comparative work and native frames follow below. |

### A counterattack changes the Army's decision

At tick 192 the same V11 save is continued with and without new Country A orders. With no intervention B sends Corps 20050 toward (−5,3), retaining its formation reserve. After the counterattack B commits reserve at 215 and selects Corps 20051 with the changed stroke from (−3,0) to (−2,3). The two active objectives and leads differ at 226. The test asserts this difference directly. At 258 B chooses to defend ground it had completed and then partly lost. The mission brief distinguishes historical completion from current possession. The live review shows 4/5 at 258, dropping to 2/5 by day 30.

A attacks from the actual new frontier at tick 192. The 3rd Division gets separate area advances every fourth day from day three. B initiated the first battle at 137 and A at 193. They initiated 1 and 18 battles respectively. The run had 792 active combat ticks, 354 B Battalion steps, 16 B captures and 3 B combat advances. A/B personnel losses were 3,897 / 7,659. These are outcomes of ordinary commands, movement, combat, supply and capture. The tests observe battles across the map, so an active combat tick is counted once even with several simultaneous battles.

## Persistence

Each comparison freezes full authority, validates metadata, decodes and restores on the same installed map and supply rules, and checks deterministic continuation. New-process workers read disk bytes and compare the resulting digest with an independently continued state. Digest values describe simulation authority, not file hashes or a rendered frame.

| Checkpoint | Bytes where recorded | Canonical digest |
| --- | ---: | --- |
| Manual split V10 t102, exact re-encode | 181636 | `4c4bf2949b15d659b58ffd2b85d9c185cd1a58ee115b9d5b021ae87da05ac33c` |
| Fresh-process split continuation t384 | | `74a66947246678d16a26e8a9b536062136e3b451d50125e92c03f9d4edf2dfa8` |
| AI B V11 t223, Allocate due 224 | 149066 | `8e52203c972356b5c2b97c8b7ed7cf9622ab8ae9d8c8fe41f72915dc00d5b529` |
| Fresh-process AI B continuation t384 | 177950 | `04bb95b0d24593b26b5b01761685bfb334297cf8aeccd4d04a1b24cb229e614e` |
| AI A V11 t271, Allocate due 272 | 156298 | `2b59128e2b7c44a805b59b46d798a89423fb3a11a1691f3488793269b43d433e` |
| AI A continuation t384 | 167550 | `1ab646b2aab5ac6d24215efb37638df4913fb78a4a64dfd8f6f2d4ff00dc9904` |
| Same-save branch point t192 | 170187 | `955f52cd5a1496e538c48bdfdae0c6f2c9a7ddf4ff5ab64de65873b16574e6fb` |
| 30 days, early offensive | 298272 | `9c20cc0a029356dc3b533ffc0a895f31512864416bce8dd49698d00411b073f1` |
| 30 days, delayed counterattack | 273517 | `05664d95e9b0a58149c6bd63dc3c85338c617d674f3793f1d8ec5d86a949da38` |
| Actual native V1 policy, V11 battle t96, exact re-encode on V2 | 163809 | `95483a268229bfa53e11329edf495d53aba2e9f42b2733e9cfb04bc88a3736e9` |

The legacy comparison proves loading and equal continuation across two current-engine branches. A new engine can change battlefield outcomes after loading. No migration claims to resurrect an operation already paused by an old executable. Native battle reload and takeover passed at 137 for B and 88 for A with identical pre/post reload digests. Manual and takeover saves retain V10.

## Commands and results

The following are the verification commands from `E:\Project-Echelon`. Each PowerShell block uses the same isolated root. Logs went to individual files under that root. The commands below omit log redirection. For an ordinary manual test use the [separate player paths](operational-ai-v2-player-checklist.md).

```powershell
Set-Location E:\Project-Echelon
$root='E:/Project-Echelon/target/operational-ai-v2'
$env:CARGO_TARGET_DIR="$root/build"
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
New-Item -ItemType Directory -Force -Path $root,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_TEST_ARTIFACT_DIRECTORY | Out-Null
git status --short --branch
git ls-remote --heads origin main Autonomous-Opponent-Operational-AI-V1 Operational-AI-V2-Dynamic-Frontlines
git rev-list --left-right --count main...Autonomous-Opponent-Operational-AI-V1
rustc -V
cargo -V
cargo fmt --all
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
$files | Set-Content "$root/included.txt"
Write-Output $files.Count
rustfmt --edition 2024 --check $files
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo build --locked --offline -p ech_app
git diff --check 40b88db
```

All four required checks passed. The workspace recorded 1,797 passed, 0 failed and 82 ignored. The macro and overview filters passed 32 and 22 respectively. Direct formatting also passed on the 39 included Rust files. Mapgen's contracts, V2 grid and imported V3 validation passed. The V3 package has 2,230 cells, 16 parents and 247 canonical river edges. Its existing warning about 66 unresolved candidate sides remains. Mandatory Po topology is complete. No map data was regenerated.

### Focused and opt-in tests

```powershell
cargo test --locked --offline -p ech_app -- --include-ignored --test-threads=1 operational_ui::dossier army_sectors opponent_brief operational_room
cargo test --locked --offline -p ech_sim --lib army_ -- --nocapture
cargo test -p ech_app frontline::tests -- --nocapture
cargo test -p ech_sim --locked --offline --test v3_playable -- --ignored --test-threads=1
cargo test --locked --offline -p ech_app -- --ignored --test-threads=1 --nocapture --skip fresh_process_worker --skip measure_save_load_idle_and_tick_adapter_overhead
cargo test --locked --offline -p ech_sim --lib -- --ignored --test-threads=1 --nocapture --skip process_worker --skip free_play_frontage_stage_profile
cargo test --locked --offline -p ech_sim --tests -- --ignored --test-threads=1 free_play_v3_army_edit free_play_v3_reinforcement free_play_v3_handoff sustainability_live_army intelligence_ legacy_v8_handoff hierarchy_v3_rivers battle_groups_v3
cargo test --locked --offline -p ech_sim --tests -- --ignored --test-threads=1 battle_groups_exit_two_fresh_process_loads_continue_through_return_exactly external_v3_disk_process_frontline_continuation logistics_v3_ logistics_mid_recovery v3_playable_ existing_v3_po v3_canonical_crossing v3_native_river v3_po_attack --skip process_worker
cargo test --locked --offline -p ech_app measure_save_load_idle_and_tick_adapter_overhead -- --ignored --test-threads=1 --nocapture
cargo test --locked --offline -p ech_sim --test command_reinforcement free_play_milan_ -- --ignored --nocapture --test-threads=1
$env:CARGO_TARGET_DIR="$root/optimized"
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_stage_profile -- --ignored --nocapture --test-threads=1
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem "$root/b-before-saves" -Filter *.echsave | Select-Object -First 1).FullName
cargo test --release --offline --locked -p ech_sim --test autonomous_opponent -- --ignored --nocapture --test-threads=1
```

In order, the focused UI, Army and frontline groups passed 20, 42 and 73. The latter two also listed one opt-in each. All five V3 playable tests passed. The five opt-in groups above passed 24, 7, 14, 15 and 1. Three Milan tests, one instrumented profile and six release opponent tests passed. Across the opt-ins that is **71 parent tests**, with no failures. The other 11 ignored names are subprocess workers exercised through their parents. Counts exclude child process success lines, focused repeats and timing reruns. The V1 sample variable points to the actual previous-build native capture. Without that optional file the fresh V2 AI restart still runs. The original opening and the initial failing primary-partition assertion used `cargo test --locked --offline -p ech_sim --test command_reinforcement free_play_milan_progress -- --ignored --nocapture`.

**Issues found during integration.** The first combined opening failed its former tick-167 regroup assertion. A real failed contact at 4/5 remained latched. Prioritising available Army staging over centre distance changed the supported opening for both sides. The updated tests require observed completion, a regroup interval, fresh accepted intent and differing roles. During development one Clippy run overlapped the new demo variant and saw the previous library. A workspace run exposed nine rendering failures from the fixture's stale material list. Sharing production setup also exposed a redundant pre-startup resource edit in one test. Both were corrected and the full suite rerun. A cross-version Hold trace revealed an extra threat at tick 13 despite identical victory at 71. The timed encounter now retains its original contact policy and quiet response window, with a regression at the tick-20 checkpoint.

### Native runs

Each row ran in a fresh PowerShell process using the setup above with `CARGO_TARGET_DIR` reset to `"$root/build"`. The launcher set the following per run, using the table name and capture type. Use a new local output directory for a repeat. The old executable is a local pre-change build. The current binary needs only `cargo build --locked --offline -p ech_app`.

```powershell
$env:CARGO_TARGET_DIR="$root/build"
$name='review-milan'
$env:ECH_SAVE_DIRECTORY="$root/$name-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
$env:ECH_STRATEGIC_WIDTH='1920'
$env:ECH_REINFORCEMENT_CAPTURE="$root/$name"
New-Item -ItemType Directory -Force -Path "$root/$name",$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
$env:ECH_FRONTAGE_REVIEW='milan'
& "$env:CARGO_TARGET_DIR/debug/ech_app.exe" --scenario=free-play
```

All rows passed. `REINFORCEMENT`, `INTERFACE` and `TIMING` mean the corresponding `ECH_*_CAPTURE` directory. Except where shown the executable is `debug/ech_app.exe` with `--scenario=free-play`. The probe driver sets the side with `ECH_FREE_PLAY_SIDE` and checks `ECH_REINFORCEMENT_COUNTRY`. Ordinary players use `--faction=b`. The timing rows use `ECH_TIMING_AUTOSTART=1` and `ECH_ROOM_BENCH=1`. The final paired runs supersede the exploratory timing capture.

| Run | Capture | Additional environment settings |
| --- | --- | --- |
| milan-before, milan-final | REINFORCEMENT | `ECH_MILAN_ROUTE=1`. Before uses `debug/baseline.exe`. |
| review-milan, review-continued, review-stalled, review-approach, review-breakthrough, review-relief, review-reduction, review-rejoin, review-merged | REINFORCEMENT | `ECH_FRONTAGE_REVIEW` set to the suffix after `review-`. |
| review-choice, review-counter, review-recapture, review-coordination | REINFORCEMENT | Same suffix, plus `ECH_FREE_PLAY_OPPONENT=1`. |
| review-coordination-a | REINFORCEMENT | `ECH_FRONTAGE_REVIEW=coordination`, `ECH_FREE_PLAY_OPPONENT=1`, both side variables B. |
| b-before, b-after, a-after | REINFORCEMENT | `ECH_OPPONENT_ROUTE=1`, `ECH_FREE_PLAY_OPPONENT=1`, `ECH_OPPONENT_RELOAD=1`, both side variables A for AI B or B for AI A. Before uses `debug/baseline.exe`. |
| final-shelf, final-assignment | INTERFACE | `ECH_SHELF_ROUTE=1` or `ECH_ASSIGNMENT_ROUTE=1` respectively. |
| final-manual, final-legacy | REINFORCEMENT | Default A and Corps-first manual B with `ECH_REINFORCEMENT_COUNTRY=B`, `ECH_REINFORCEMENT_CORPS_FIRST=1`. Both use Free Play. |
| final-pending | REINFORCEMENT | `ECH_HANDOFF_ROUTE=1`, `ECH_HANDOFF_PENDING=1`. |
| final-delegation | REINFORCEMENT | `ECH_INTELLIGENCE_ROUTE=1`, `ECH_COMMANDER_DEMO=1`. |
| legacy-v2 | OVERVIEW | `--scenario=italy`, `ECH_OVERVIEW_CAPTURE=1`, `ECH_OVERVIEW_CAPTURE_DIR="$root/legacy-v2"`. |
| frames-before, frames-baseline, frames-candidate | TIMING | First two use `debug/baseline.exe`. Last uses the V2 build. |
| confirm-b, confirm-milan, confirm-defence | REINFORCEMENT | Final rebuild with `--scenario=free-play --faction=b` for coordination as B against AI A, then `--scenario=free-play --faction=a` for milan and breakthrough as A in Manual. |

The end-to-end probes compare live player HUD text with retained simulation evidence and check the queue, ownership and digest around inspection and reload. The screenshot cases are opt-in fresh-session starts. Loading a normal save retains the saved actor and controller. A stopped review can be played freely when the capture variable is absent.

## Performance and work limits

The V1 diagnostic at tick 102 reported Army revision 16 with both child edge lists empty. Its original `free_play_milan_progress` assertion failed with `left: MultiComponent` and `right: Complete` when the new partition expectation was introduced. The final test still checks both participant snapshots and the exact ordered partition. The two additional manual pocket branches use no direct authority mutations.

The actual native save and reload digests were `7940e3ece1a5adda0420e274177208a43b2c3242cea7457e2be8fb4809a42323` for AI B and `1f4c2cb3cf55b8c4581f9f051f8e3ee570cc23bf04e95573a9b5d3b942d90e16` for AI A. The temporary-duty regression loans one physical Battalion from the independent Brigade to the independent Regiment for twelve ticks and tests rejection of an enduring transfer during the loan. Both branches retain the original Regiment on return. The opponent cannot cancel the player's pending handoff.

The stage comparison used the same machine and installed map. A source archive at `40b88db` received only the common opening-command harness and test-only timer hooks for the baseline. Before and after ran consecutively, away from the large workspace compiles. The table shows mean microseconds per measured tick, V1 → V2. The inputs are the same player orders but their outcomes diverge. These measurements include the extra useful work that the old suspensions removed. The table describes the Free Play run before the final timed-encounter compatibility guard. The final legacy digest comparison below uses that guard.

| Work, µs per tick | Milan | Rejoin | Breakthrough | AI B |
| --- | ---: | ---: | ---: | ---: |
| Tick | 618.8 → 2130.7 | 540.5 → 3206.9 | 192.7 → 201.1 | 1986.3 → 1352.5 |
| Topology | 101.4 → 274.0 | 23.2 → 352.1 | 3.4 → 3.5 | 106.7 → 69.4 |
| Army | 0.8 → 2.9 | 0.3 → 3.5 | 0.0 → 0.1 | 1.8 → 1.1 |
| Offensive | 221.2 → 829.9 | 0.1 → 1156.4 | 0.1 → 0.1 | 684.0 → 335.8 |
| Defence | 136.3 → 521.0 | 220.5 → 875.6 | 95.2 → 102.8 | 584.7 → 433.7 |
| AI reviews | 0.0 → 0.1 | 0.0 → 0.1 | 0.0 → 0.0 | 18.7 → 16.9 |
| Movement | 30.3 → 67.7 | 202.6 → 257.0 | 67.4 → 66.8 | 51.9 → 32.7 |
| Combat | 5.1 → 23.4 | 1.9 → 46.8 | 0.5 → 0.5 | 29.9 → 4.6 |

| Real V3 case | V1 median / p95, ms | V2 median / p95, ms | Active combat ticks | Topology rebuilds | Splits / merges in V2 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Milan 5–384 | 0.011 / 3.375 | 1.847 / 6.637 | 53 → 135 | 39 → 98 | 2 / 0 |
| Rejoin 103–384 | 0.055 / 0.994 | 2.329 / 7.254 | 90 → 167 | 6 → 72 | 1 / 1 |
| Breakthrough 97–384 | 0.020 / 0.530 | 0.028 / 0.581 | 32 → 32 | 1 → 1 | 0 / 0 |
| AI B 1–384 | 1.561 / 5.007 | 1.062 / 3.572 | 223 → 112 | 77 → 53 | 0 / 0 |

The largest observed V2 rejoin tick was 29.54 ms. The higher cost is material. The Army reconsidered 103 times in that case, offensive work rose from 0 to 563 reconsiderations and defence from 144 to 460. Milan had 263 ticks with a committed closed component, 132 Army reviews and 538 offensive reconsiderations. AI B's lower average includes fewer battle ticks. It should not be read as a general speed increase.

Each profile warms up an untimed reference and checks three replays for full state equality. Tick samples are pooled, including idle ticks. Counts refer to one replay. The clock includes instrumentation but excludes fixture construction, snapshot comparisons and observer scans outside each tick. Nested intervals are subtracted. Topology includes projection and publication. Army covers intent and delegation synchronisation. Offence includes reorganisation, defence includes fallback, AI includes both scheduled controller types and their command admissions. Movement includes intent processing. Combat measures the combat pass. Other work, including summaries, supply, HQ and recovery, explains the remaining time. Rounded zeros include inactive calls. The timers are compiled only for tests.

### Other workloads

* The separate 30-day early-attack release run changed from median / p95 0.030 / 3.053 ms in V1 to 0.121 / 3.844 ms in V2. There were 230 reviews and eight country submissions. The delayed case measured 0.101 / 3.247 ms with 123 reviews and 13 submissions. Each peaked at one submission per tick. These campaigns use different player streams.
* In the legacy V3 playable benchmark all three 601-entry authority files are byte-identical across versions, including the Hold checkpoint at 20. Every case also verified restart and repeat work equality. Ongoing tick median / p95, µs, across three 600-tick repeats changed from 7.9 / 1054 to 6.9 / 866.8 uncommanded, 202.4 / 2986.4 to 203.0 / 2854 Hold and 11.4 / 293.3 to 10.3 / 168.7 Capture and Hold. The final legacy rerun overlapped other checks. Treat these timings as indicative.
* The separate commander workload measured an 81-unit Army attack at 44.4 / 1445.8 → 40.0 / 1413.3 µs Manual and 78.0 / 1583.8 → 66.9 / 1515.6 µs Assisted. These are the medians of three run medians and p95s. The 78-unit Manual Free Play case remained 0.4 / 18.7 µs. No synthetic case simulates real combat.

| Synthetic hierarchy | Manual median / p95 both, µs | Assisted V1, µs | Assisted V2, µs |
| ---: | ---: | ---: | ---: |
| 1,000 | 0.3 / 0.4 | 2.0 / 4.2 | 1.9 / 3.8 |
| 5,000 | 0.3 / 0.4 | 12.4 / 20.3 | 11.6 / 18.5 |
| 10,000 | 0.3 / 0.4 | 24.4 / 33.9 | 16.3 / 20.2 |
| 20,000 | 0.3 / 0.4 | 42.1 / 72.1 | 19.1 / 20.7 |

The initial synthetic backlogs drained with at most 16 local evaluations per tick. At the recorded later sample two periodic jobs remained in the 10,000-unit case on both versions. Counts were unchanged. Machine load and different benchmark start times make the timing differences inconclusive as an optimisation claim.

### Native frames

Debug executable without debug symbols, 1920 × 1080, scale 1. Five seconds of warm-up then 60 frames per activity. The table shows median / p95 in ms. Frame intervals measure the application loop. This is independent of the headless release campaign and does not measure monitor scanout.

| Activity | V1 schedule | V2 schedule | V1 frame interval | V2 frame interval |
| --- | ---: | ---: | ---: | ---: |
| Paused | 36.21 / 38.25 | 36.86 / 41.08 | 39.28 / 41.37 | 39.91 / 44.21 |
| Pan | 37.18 / 42.12 | 37.25 / 38.15 | 42.14 / 47.49 | 42.25 / 43.31 |
| OOB search | 36.28 / 46.30 | 37.36 / 46.63 | 39.34 / 51.95 | 40.38 / 52.19 |
| Speed 4 | 38.91 / 41.41 | 39.23 / 41.58 | 43.96 / 46.88 | 44.21 / 47.86 |

The paused p95 rose 2.84 ms. Search and running medians also rose slightly. The Speed 4 segments delivered 85 and 86 ticks. Native opponent captures also stepped up to two simulation ticks per frame through actual battles. With other builds running, median / p95 PreUpdate intervals were 81.61 / 156.56 ms for B and 107.04 / 177.07 ms for A. Capture steps and OS scheduling add overhead. These intervals are unsuitable for estimating release frame rate.

### Benchmark commands

The before-stage harness was isolated from the checkout. The original normal benchmarks used the unmodified V1 source before development. The profile copy used the same test driver and timings with V1 gameplay. `baseline` below refers to that local comparison archive. The second command runs the standalone profile available in this branch. The loop ran once on each version with the corresponding phase name. The final playable repeat uses its own output path.

```powershell
$env:CARGO_TARGET_DIR="$root/baseline-build"
cargo test --manifest-path "$root/baseline/Cargo.toml" --offline --locked --release -p ech_sim --lib free_play_frontage_stage_profile -- --ignored --nocapture --test-threads=1
$env:CARGO_TARGET_DIR="$root/optimized"
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_stage_profile -- --ignored --nocapture --test-threads=1
$phase='after'
foreach ($bench in 'intelligence_baseline','intelligence_benchmark','v3_playable_benchmark') {
 $argsBench = @("$root/$bench-$phase.json")
 if ($bench -eq 'v3_playable_benchmark') { $argsBench=@('--ticks=600','--repeats=3',"--output=$root/active-$phase") }
 cargo run --release --locked --offline -p ech_sim --example $bench -- @argsBench *> "$root/$bench-$phase.log"
 Get-Content "$root/$bench-$phase.log" -Tail 4
 if ($LASTEXITCODE -ne 0) {exit $LASTEXITCODE}
}
cargo run --release --locked --offline -p ech_sim --example v3_playable_benchmark -- --ticks=600 --repeats=3 "--output=$root/active-final"
Get-ChildItem "$root/active-before/*-authority-digests.json" | ForEach-Object { $other=Join-Path "$root/active-final" $_.Name; "$($_.Name) $((Get-FileHash $_.FullName).Hash -eq (Get-FileHash $other).Hash)" }
```

## Delivery manifest

Use `git rev-parse HEAD` on `Operational-AI-V2-Dynamic-Frontlines` for the publication commit. The comparison base is `40b88db`. Source changes are grouped below in commit order.

| Commit | Scope |
| --- | --- |
| `b595dd0` | Primary proof, contracted scopes, contact exclusions, passive classifications and safety tests. |
| `4b9e6b9` | Admitted Milan and breakthrough openings, real capture, pocket reduction and disk continuation. |
| `51bcf51` | Defensive warning, priority, coverage protection and breakthrough evidence. |
| `8e0f0c1` | Staging-aware survey, Army follow-up, Corps roles, policy compatibility and pending AI restart. |
| `9628db4` | Reducing or reconnecting the same pocket, unsafe boundary split tests and test-only per-stage profiling. |
| `02c0c6f` | Alternative player command stream from a day-two checkpoint and second 30-day campaign. |
| `d6138d4` | Inspector and AI brief, current-generation row highlights, shared rendering setup and tests. |
| `8fe9a38` | Paused review starts, native battle, reload, assignment and takeover checks. |
| `12bc662` | Historical timed-encounter response rules and V1 Hold snapshot regression. |
| Evidence and guide | Native frames, current documentation, verification and player controls. |

The paths below cover the complete branch difference. `ech_app` contains map layers, dossier, UI tests, HUD brief, session starts and native capture adapters. `ech_sim` contains rules, Free Play fixtures, ownership, controller policy, passive observations, work measurement and replay tests. The remaining files cover repository guidance, current and historical documentation and original captures.

```text
AGENTS.md
README.md
crates/ech_app/src/frontline.rs
crates/ech_app/src/frontline/army_sectors.rs
crates/ech_app/src/frontline_integrity_tests.rs
crates/ech_app/src/hud/opponent.rs
crates/ech_app/src/hud/strategic/reinforcement_probe.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/milan.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/opponent.rs
crates/ech_app/src/offensive.rs
crates/ech_app/src/operational_ui.rs
crates/ech_app/src/operational_ui/dossier.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/operational_ui/dossier/responsibility.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_sim/src/defensive.rs
crates/ech_sim/src/diagnostics.rs
crates/ech_sim/src/free_play.rs
crates/ech_sim/src/free_play/frontage_demo.rs
crates/ech_sim/src/free_play/intelligence_demo.rs
crates/ech_sim/src/frontline/topology.rs
crates/ech_sim/src/operational_command.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/army_boundary_tests.rs
crates/ech_sim/src/state/army_operations.rs
crates/ech_sim/src/state/army_operations/restructure.rs
crates/ech_sim/src/state/army_operations/sector_tests.rs
crates/ech_sim/src/state/army_partition_tests.rs
crates/ech_sim/src/state/defensive.rs
crates/ech_sim/src/state/defensive_tests.rs
crates/ech_sim/src/state/frontage_profile.rs
crates/ech_sim/src/state/frontage_topology.rs
crates/ech_sim/src/state/frontage_topology_tests.rs
crates/ech_sim/src/state/intelligence/observation.rs
crates/ech_sim/src/state/opponent.rs
crates/ech_sim/src/state/opponent/observation.rs
crates/ech_sim/src/state/opponent/observation/coordination.rs
crates/ech_sim/src/state/opponent/observation/tests.rs
crates/ech_sim/src/state/opponent/operations.rs
crates/ech_sim/src/state/opponent/organisation.rs
crates/ech_sim/src/state/opponent/roles.rs
crates/ech_sim/src/state/opponent/tests.rs
crates/ech_sim/src/state/opponent/validation.rs
crates/ech_sim/src/state/progress.rs
crates/ech_sim/tests/autonomous_opponent.rs
crates/ech_sim/tests/autonomous_opponent/continuation.rs
crates/ech_sim/tests/autonomous_opponent/initiative.rs
crates/ech_sim/tests/autonomous_opponent/restart.rs
crates/ech_sim/tests/command_reinforcement.rs
crates/ech_sim/tests/command_reinforcement/split.rs
crates/ech_sim/tests/v3_playable.rs
docs/architecture.md
docs/autonomous-opponent-operational-ai-v1.md
docs/images/operational-ai-v2/after-112.png
docs/images/operational-ai-v2/after-384.png
docs/images/operational-ai-v2/approach.png
docs/images/operational-ai-v2/before-112.png
docs/images/operational-ai-v2/before-384.png
docs/images/operational-ai-v2/before-ai.png
docs/images/operational-ai-v2/breakthrough.png
docs/images/operational-ai-v2/choice.png
docs/images/operational-ai-v2/contact.png
docs/images/operational-ai-v2/continued.png
docs/images/operational-ai-v2/corps.png
docs/images/operational-ai-v2/counter.png
docs/images/operational-ai-v2/failed.png
docs/images/operational-ai-v2/lead-a.png
docs/images/operational-ai-v2/lead-b.png
docs/images/operational-ai-v2/merged.png
docs/images/operational-ai-v2/pocket.png
docs/images/operational-ai-v2/recapture.png
docs/images/operational-ai-v2/reduction.png
docs/images/operational-ai-v2/regroup.png
docs/images/operational-ai-v2/reserve.png
docs/images/operational-ai-v2/split.png
docs/images/operational-ai-v2/third.png
docs/northern-italy-free-play.md
docs/operational-ai-v2-dynamic-frontlines.md
docs/operational-ai-v2-player-checklist.md
docs/operational-ai-v2-verification.md
```
