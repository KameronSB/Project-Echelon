# Project Echelon · Command UX V1.1 acceptance

For the exact clicks, expected results and screenshots, start with the [15-minute smoke and extended play guide](command-ux-v11.md). The [independent verification](command-ux-v11-independent-verification.md) includes both sides' results, work counts, timings, memory and deterministic comparison. Download the [nine underlying simulation measurements](evidence/command-ux-v11-stabilisation/simulation.zip) and run `python tools/analyse_command_ux_v11_transition.py <unpacked-directory>` to regenerate [the summary](evidence/command-ux-v11-stabilisation/sim-summary.json).

## Scope and starting point

Work began with a clean checkout of `KameronSB/Project-Echelon`. Local and remote `Command-UX-Performance-V1` identified `b67f60074f39a6dc24277708a74e7f13953eb7c9`. Local and remote `main` identified the merge of PR #10 at `79647c94251e68bd1378289a88756d19967d5c9a`, eight commits behind the UX work. The agreed publication target for this corrective work is the current UX branch only.

The four specialist roles were requested as GPT-6.2 Sol High. The model listing and launch settings were checked. All four accepted the requested configuration with no reported fallback. No independent runtime attestation of backend hardware or model routing is available. Initial audits were read-only. The specialists used isolated detached worktrees rooted at the UX revision, shared the command and evidence contracts, and did no nested delegation.

| Responsibility | Contribution |
| --- | --- |
| A | Reproduced deployment and transfer failures, implemented release and retention rules, then independently identified the detached organic Corps selection edge case. |
| B | Traced idle Army and Corps admission, implemented reviewed subordinate replacement, recovery actions and ownership checks, and reviewed HQ selection. |
| C | Built the milestone browser, scenario guidance, controls, Next test, browser interaction checks and walkthrough. |
| D | Independently reproduced both sides, exercised live command transitions and protections, measured paired workloads, compared authority traces and checked stale joins. |
| Lead | Integrated and reviewed the work, added prepared openings, multi-HQ selection, deployment previews, native routes, fresh Free Play acceptance and release verification. |

## What reproduced

The first native runs used the original production paths at `b67f600` with opt-in observation and pointer instrumentation. Direct country-command tests used the installed V3 map and ordinary admission. No deployment positions or handoff results were injected.

| Symptom | Earlier result | Corrected behaviour |
| --- | --- | --- |
| Assembled Corps gets a line but stays behind | Two Divisions reached assembly. All 18 Battalions were listed on the new line, all 21 leases including HQs persisted and none of the eight positions filled. The native run still had no physical coverage by tick 1,400. | Confirmation identifies which holds and moving members will be replaced. The accepted line releases compatible claims and runs the existing deployment solver. The prepared native run progressed from tick 600 to 8/8 physically held at tick 719 with 18 assigned and zero live march claims. |
| 1st Division transfer expires | A blanket relocation check blocked both a moving Division and a completed hold, with expiry at 96 ticks. | A reporting change retains the command's own compatible march. A branch departing a shared superior march releases only its claims. A join must resolve protected ownership first. |
| Army cannot move without a line | A genuinely idle Army already marched in fresh Free Play. The failure reproduced with its subordinate Corps moving or holding. Every eligible member of that Corps was excluded, leaving no participating Battalions. | A player Army order reviews the specific subordinate orders it replaces. The OOB route offered 18 Battalions and four HQs, reviewed 21 subordinate claims and checked physical arrival of the Army march. |
| Ctrl-double-click loses the second root | Separate card selection and the simulation batch already worked. With HQ input, the second Ctrl gesture toggled the physical HQ twice and left only command 110 selected. | Matching completed clicks with Ctrl add the whole command and remove only the transient HQ. Other physical recipients still prevent a whole-command march. Cards and OOB rows keep Ctrl toggle behaviour. |

![Earlier Corps still holding at assembly](images/command-ux-v11/before-hold.png)

![Earlier attempt to select both HQs](images/command-ux-v11/before-multi.png)

## Continuous test and review findings

A manual sandbox opened with the normal Country A roster, no staged commands and no opponent. The native input route created a Corps from 130 and 140, marched independent 110 to (-7, 6), observed arrival at tick 136 and checked the reporting change at tick 206. It compared the retained plan, each order, lease and physical position before and after transfer. A pointer stroke along the border assigned all 27 Battalions. All eight positions filled, eight members of 110 changed position and no old march remained live. V ended the Corps line at tick 471 without undoing the transfer. The new Corps march arrived at tick 621. Every current participant had its own planned position and matching owner. Frame pacing affects the observed pause ticks.

The initial retry after V still had Organise open. Closing it and reselecting the Corps exposed the normal map-order path. The walkthrough and pointer route include this step. Native checks inject Bevy input before focus processing and use real projected map locations, shelf cards, clipped rows and rendered buttons. The harness adjusts the camera, window and OOB filter for reproducibility. Save/load and some older selection checks use existing application adapters. These are repeatable programmatic workflows. The physical desktop input attempt failed because the Computer Use native pipe was unavailable, so unscripted human input, hardware mouse timing and OS-level focus remain unverified.

Review found that administrative ancestry could discard a detached organic Corps when its former Army was selected alongside it. Movement, recall and whole-command selection now consider effective ancestry. Structural changes retain their administrative checks. A regression forms an Army, unassigns its organic Corps, includes an overlapping subordinate and a duplicate in the selection, admits two disjoint marches and checks every resulting lease.

A new march invalidates an older explicit join review even if the number of members is unchanged. The existing monotonic review field includes the march allocator for joins. An unrelated new march can consequently require a fresh join review. Pending retry remains governed by the retained authorities and responsibilities. Legacy structural transfer admission stays strict. The player path uses reviewed handoffs. No simulation save schema, map data, dependency pins or AI policy changes are required.

## Verification commands

These are the integrated verification commands, grouped by purpose. They ran on Windows MSVC with Rust 1.98.0, locked repository dependencies, offline Cargo, a separate target directory and isolated saves, preferences and artifacts. The tests used the installed V3 package at `map-generation/output/northern-italy-v3`. The release replay suite used the preserved historical V3.1 checkpoints and the earlier V1 save. Set `ECH_V31_LEGACY_CHECKPOINTS` and `ECH_V1_OPPONENT_SAMPLE` to their local locations when repeating those checks.

### Workspace and app

```powershell
cargo fmt --all
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo build --offline --locked -p ech_app
cargo build --offline --locked --release -p ech_app
cargo run -p ech_app -- --scenario=free-play --faction=A
```

The explicit app launch used `ECH_FRONTAGE_REVIEW=march-release`, `ECH_STRATEGIC_WIDTH=1920` and a fresh directory in `ECH_MARCH_REVIEW_CAPTURE` for a bounded native session. The map commands validate existing inputs and print the grid contract.

```powershell
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app -- --test-threads=1 ctrl_hq_promotion ctrl_clicks_pair retained_corps_march report_only_review access_above_frontline review_next_navigation
cargo test -p ech_app -- --test-threads=1 command_cards shelf roster command_lines movement::tests historical_generation_cannot reference:: parent_shortcut march_rejection frontline::tests formation_overview_local micro_stack_arrival readiness_raster selected_counter_preserves
cargo test -p ech_sim --lib -- player_orders relocation::deployment::player player_march
cargo test -p ech_app -- --test-threads=1 rapid_ relocation march_review scenario_browser_tests movement::tests selection::tests
cargo test -p ech_sim --test command_ux_v11_regression --test command_ux_stabilisation_movement --test command_transitions_v11 -- --ignored --test-threads=1 --nocapture
```

### Extended and compatibility runs

```powershell
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
cargo test -p ech_sim --test formation_movement_v12 -- --ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
cargo test --offline --locked --release -p ech_sim --test formation_movement_v12 -- --ignored --nocapture --test-threads=1
cargo test --release -p ech_app scenario_catalogue::reviews::tests::review_browser_model_timing -- --ignored --exact --nocapture
```

The [simulation verification report](command-ux-v11-independent-verification.md) contains the separate instrumented workers, commands and paired results. The [native renderer profile](#native-renderer-and-memory) uses a matched workload across four runs.

### Native pointer runs

Use a debug build for pointer routes. In these commands `$root` is the fresh local evidence directory, `q.exe` is the first integrated debug binary and `final.exe` the final build. The same runner accepts a single case name for a shorter check. The sample harness uses the ordinary launch and application controls, with pre-focus framework input. The earlier comparison runs used the uncorrected production sources and the same relevant interaction sequence.

```powershell
./tools/command_ux_native.ps1 -Binary "$root/q.exe" -OutputDirectory "$root/q-native" -Cases 'stable-ux-active-transfer','stable-ux-hold-front','stable-ux-multi','stable-flow','stable-oob','stable-ux-held-transfer','stable-march-pending','stable-ux-idle-army','stable-corps','stable-multi','stable-ctrl','stable-army','stable-cards','handoffB','handoffA','pending','browser'
./tools/command_ux_native.ps1 -Binary "$root/final.exe" -OutputDirectory "$root/all" -Cases 'browser','stable-ux-hold-front','weak','local-small','reserve','reinforce','contact','advantage-large','human-A','human-B','ux','uxline','direct-march-join','direct-march-army-move','direct-march-advance','direct-march-release','pointer','direct-march-regiment','direct-march-organic','direct-march-brigade','direct-march-direct','stack','rapidA','rapidB','legacy','march-full','march-duty','march-release','march-join','march-army-move','march-advance','hostile-click','march-partial','march-load','march-two','mission','recovery','inspect','reduce','reconnect','sectors','ai-a','ai-b','small','transfer','continued','stalled'
```

## Verification results

All four required workspace commands exited successfully. The final debug test run reported 1,892 passes, zero failures and 130 opt-in entries. Both the direct include formatting check and the release build passed. The release build still reports the 31 pre-existing release-profile warnings about unused code and imports, also present in the baseline release log. The required strict workspace Clippy command ran with warnings denied and passed. Earlier integration builds caught a typed frontline rejection needing its UI hint, a single-character string append, and a release build reference to a debug-only geometry helper. All three were fixed and the affected checks reran.

| Checks | Observations |
| --- | --- |
| Core pointer and review filters | Six focused cases passed, including Ctrl pairing, mixed recipients, ownership navigation, cancellation and Next test. |
| Formation selection and movement | 17 simulation movement checks and 107 app checks passed. All 14 new V3 transition regressions passed. |
| Presentation | 34 macro, 23 overview and 143 UX-filtered checks passed. Three opt-in UX cases were also included in the separate runs. |
| Extended runs | 99 passes in the general opt-in run, one roster, five measurements, three debug and three release V1.2, five release frontage and 31 reported release AI, movement and strength passes including subprocesses. These totals overlap. |
| Data | Mapgen, external validation and grid-contract commands exited successfully. The existing 2,230-cell, 16-parent V3 package had 247 canonical river edges. The existing warning about unresolved candidate coverage on 66 shared sides remains. Mandatory Po topology passed. No terrain was regenerated. |
| Compatibility | Historical Free Play replay, both countries' pending work, active operations and takeover, save/restart, containment, intelligence, battle group return and active battle protection passed. |

The [suite totals](evidence/command-ux-v11-stabilisation/checks/suites.csv) include nested worker processes. The [opt-in index](evidence/command-ux-v11-stabilisation/checks/opt-in.csv) maps the 130 entries to their invocations. Ten subprocess-only helpers have explicitly identified passing parent tests. The historical checkpoint producer was left on its historical source revision. The current build consumed the preserved checkpoints. The [native inventory](evidence/command-ux-v11-stabilisation/checks/native.csv) records individual process exits and the [pointer observations](evidence/command-ux-v11-stabilisation/checks/pointer-observations.txt) retain the main before and after assertions.

### Native and browser observations

The native inventory covers 62 distinct routes. All 13 stability routes passed, along with the prior 49 command, browser, battle, strength, AI, movement and save routes. The tests exercised pointer selection on the map, shelf and OOB, compact 1280 × 720 controls at 125%, close Tactical, macro and overlapping counters, admission while paused and travel while running. The 25-checkpoint stack route includes real retained UI hit targets. The browser route exercised search, a selected brief, launch and F1. Separate tests checked replacement cancellation. Separate tests cycled all 57 review keys and checked that prepared state did not leak into fresh Free Play. The Battle Groups and Supply scenario is a distinct existing scenario reachable from its own category.

A screenshot inspection caught an F1 wording error. HQ Ctrl-double-click adds a formation. Ctrl-click on a card or row toggles it. The amended text also identifies the upper defence estimate as the force ratio denominator. The final binary rebuilt in debug and release and the workspace suite passed again. A final `ux` and `browser` repeat captured the corrected wording. The pointer logs distinguish the integrated runs from later repeats.

```powershell
./tools/command_ux_native.ps1 -Binary "$root/keys.exe" -OutputDirectory "$root/keys" -Cases 'ux','browser'
```

![Compact controls after correcting Ctrl-double-click guidance](images/command-ux-v11/compact.png)

![Macro view of the selected command line showing held and incoming separately](images/command-ux-v11/macro.png)

The following measurements use 101 alternating model samples in the quiet release run. The baseline is the prior static row builder in the paired test. The numbers measure building the menu model, excluding rendering and loading the map. Search runs only on browser state changes over the bounded catalogue. A retained-identity regression checks unchanged frames.

| Model | Buttons | Median µs | p95 µs | p99 µs | Maximum µs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Earlier list | 54 | 7.9 | 10.1 | 12.2 | 21.1 |
| Default categories | 15 | 5.9 | 7.6 | 10.3 | 10.9 |
| Exact `ux-multi` search | 7 | 76.3 | 79.7 | 90.7 | 94.8 |

### Interpreting the simulation measurements

There is real extra work for newly successful orders. Side A / B median held-front admission rose from 0.585 / 0.575 ms to 2.964 / 6.943 ms. The earlier order left 18 Battalions on their old leases. The current admission validates replacement, releases routine duties and admits actual deployment. Transfers now complete at about 0.5 ms instead of returning an early pending receipt. The existing planner and order indexes remain in use.

The [paired transition tables](command-ux-v11-independent-verification.md#paired-measured-results) include median, p95, p99, maximum, memory and work for both factions. The mixed run covers 2,000 active units in a 20,000-unit world. Across both pairs, the 281 sampled authoritative states agreed. The 2,000 arrivals, zero ending backlog and 500 searches visiting 69,200 proposal nodes also agreed. The maximum in each repetition fell on tick zero, with 18,000 command-summary unit visits, zero fixed-tick movement routing and zero HQ reservation visits. Mixed p95 and p99 improved in one pair and increased in the other. Observed maxima decreased in both. These results do not establish a broad speedup.

## Native renderer and memory

The paired test used a preserved release executable from the UX revision and the corrected release build, in reference, candidate, candidate, reference order with compilation and pointer runs stopped. Each run used fresh isolated saves and preferences. The recorded frame intervals include scheduling and presentation. They cannot isolate GPU work or prove a long-session memory bound.

```powershell
$ErrorActionPreference = 'Stop'
$assets = $env:ECH_V3_ASSET_DIR
Copy-Item -LiteralPath "$old/d-build/release/ech_app.exe" -Destination "$root/integrated.exe"
$room = @('manual','milan','dual','battle')
$tools = './tools/command_ux_render_profile.ps1'
& $tools -Executable "$old/integrated.exe" -OutputDirectory "$root/reference-1" -MapDirectory $assets -Cases $room -SampleTimeline
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/integrated-1" -MapDirectory $assets -Cases $room -SampleTimeline
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/integrated-2" -MapDirectory $assets -Cases $room -SampleTimeline
& $tools -Executable "$old/integrated.exe" -OutputDirectory "$root/reference-2" -MapDirectory $assets -Cases $room -SampleTimeline
python tools/analyse_command_ux_render_profile.py "$root/reference-1" "$root/integrated-1" "$root/integrated-2" "$root/reference-2" | Set-Content -Encoding UTF8 "$root/integrated-summary.txt"
```

[Full distributions](evidence/command-ux-v11-stabilisation/render/summary.txt) · [Memory and CPU](evidence/command-ux-v11-stabilisation/render/memory.csv) · [Raw captures](evidence/command-ux-v11-stabilisation/render/captures.zip)

Use the preserved baseline release executable under `$old` and the corrected executable in `$root`. Both used the same installed map. All 12 fixed workloads completed 600 frames each. The start and end digests matched within each scenario over 240 running ticks per launch. The running phase entries below pool two runs, with 480 intervals and 480 simulation ticks per row. Times are median / p95 / p99 / maximum in milliseconds. Peak process working set is in MiB.

| Scenario | Build | Frame interval | Simulation tick | Peak working set |
| --- | --- | --- | --- | ---: |
| Manual | b67f600 | 5.611 / 10.998 / 11.616 / 12.087 | 0.014 / 0.105 / 0.152 / 1.962 | 698.7 |
| Manual | V1.1 | 5.343 / 6.689 / 8.791 / 10.372 | 0.013 / 0.100 / 0.142 / 2.075 | 677.0 |
| Milan | b67f600 | 8.525 / 14.985 / 17.162 / 20.593 | 1.911 / 5.173 / 7.212 / 8.122 | 841.3 |
| Milan | V1.1 | 8.478 / 14.539 / 16.291 / 19.102 | 1.938 / 5.095 / 6.987 / 7.313 | 837.2 |
| Dual | b67f600 | 9.460 / 14.165 / 15.737 / 19.164 | 2.434 / 5.139 / 7.264 / 9.725 | 846.2 |
| Dual | V1.1 | 10.090 / 15.755 / 19.028 / 21.540 | 2.539 / 5.378 / 7.478 / 9.082 | 803.5 |

In each running phase the reference and candidate matched on tactical source visits and counter uploads. Manual used 18,720 visits and zero uploads, Milan 10,829 and 1,459, and Dual 10,166 and 2,639. The dual-front frame p99 was worse, particularly in the second candidate run. Both Update and PostUpdate slowed in that run. The charted work counts alone do not explain the difference.

### Active battle

Six active dense-battle stages run in one process at 1920 × 1080, 1366 × 768 and 1366 × 768 at 125% scale, with the battle panel closed and open. All 24 stages advanced five real simulation ticks and matched the independent state. The pooled frame distributions were 5.004 / 12.302 / 13.074 / 20.206 ms over 10,635 baseline frames and 5.143 / 9.879 / 12.666 / 42.306 ms over 10,596 candidate frames. The longest candidate interval occurred at frame 485 of the second run's 1920-open stage. Its recorded Update and PostUpdate took 1.142 and 7.850 ms, leaving most of that interval outside those two measurements. The cause cannot be identified from these samples.

Process sampling used a 20 ms wait, measuring whole-process working set and private bytes. Within each active stage, the median for 1.5–2.5 seconds after the post-warmup capture is compared with the median for 4.5–5.5 seconds. Capture times are approximate. The first second allows the capture to settle.

| Build | Peak working set by run, MiB | Peak sampled private by run, MiB | Median working set change per stage, MiB | Median private change per stage, MiB |
| --- | --- | --- | ---: | ---: |
| b67f600 | 778.0 / 778.5 | 1,099.3 / 1,099.6 | +0.33 | +0.06 |
| V1.1 | 730.6 / 778.9 | 1,146.6 / 1,111.9 | +0.36 | +0.01 |

The highest candidate private peak exceeded the highest reference by 47.0 MiB. The largest candidate increase between interior windows was 2.00 MiB private and 2.19 MiB working set. Small median within-stage changes and variable peaks deserve separate interpretation. This short test cannot rule out longer-term growth.

### Reverse-order check

To investigate the slower dual-front run and the battle outlier, the same workers ran in candidate, baseline, baseline, candidate order for Dual, with another active-battle pair in candidate-first order.

```powershell
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/retest-c1" -MapDirectory $assets -Cases dual,battle -SampleTimeline
& $tools -Executable "$old/integrated.exe" -OutputDirectory "$root/retest-b1" -MapDirectory $assets -Cases dual,battle -SampleTimeline
& $tools -Executable "$old/integrated.exe" -OutputDirectory "$root/retest-b2" -MapDirectory $assets -Cases dual -SampleTimeline
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/retest-c2" -MapDirectory $assets -Cases dual -SampleTimeline
python tools/analyse_command_ux_render_profile.py "$root/retest-c1" "$root/retest-b1" "$root/retest-b2" "$root/retest-c2" | Set-Content -Encoding UTF8 "$root/retest-summary.txt"
```

[Repeat distributions](evidence/command-ux-v11-stabilisation/render/retest/summary.txt) · [Process memory](evidence/command-ux-v11-stabilisation/render/retest/memory.csv) · [Repeat raw captures](evidence/command-ux-v11-stabilisation/render/retest/captures.zip)

All four repeated Dual runs matched the first series' final digest and the same visit and upload counts. Every repeated battle stage again matched independent state.

| Repeat | Baseline frame ms | V1.1 frame ms | Baseline tick ms | V1.1 tick ms |
| --- | --- | --- | --- | --- |
| Dual | 9.313 / 13.923 / 15.800 / 18.887 | 9.671 / 14.459 / 16.434 / 18.354 | 2.424 / 5.307 / 7.534 / 9.089 | 2.420 / 5.200 / 7.408 / 8.328 |
| Battle | 4.692 / 5.687 / 6.291 / 18.101 | 4.955 / 7.015 / 12.125 / 15.585 | Five ticks per stage | Five ticks per stage |

The 42 ms maximum did not recur. The repeated Dual median remained 3.8% slower with a 4.0% higher p99. Battle p99 was worse in the repeat despite improving in the first series. The repeat peaked at 713.9 / 775.6 MiB working set and 1,095.2 / 1,120.9 MiB private for baseline / candidate. Median private changes per stage were 0.00 / +0.38 MiB. These results leave a renderer-tail and peak-memory concern. The captures show no extra fixed-tick routing, tactical source visits or counter uploads explaining it. The command corrections preserve the compared authoritative outcomes outside their intended changes. Broader renderer optimisation and sustained memory investigation remain open.

## Changed files

The development branch changes 86 files relative to `b67f600`. Each path below is relative to the repository root.

```text
crates/ech_app/src/counter_access.rs
crates/ech_app/src/frontline.rs
crates/ech_app/src/frontline/authoring.rs
crates/ech_app/src/hud.rs
crates/ech_app/src/hud/reference.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/handoff.rs
crates/ech_app/src/operational_ui.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/handoff.rs
crates/ech_app/src/personnel_ui/handoff/briefing.rs
crates/ech_app/src/personnel_ui/review.rs
crates/ech_app/src/personnel_ui/tests/organisation.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/relocation_probe/march.rs
crates/ech_app/src/relocation_probe/stability.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/selection.rs
crates/ech_app/src/selection/groups.rs
crates/ech_app/src/session.rs
crates/ech_app/src/toolbar.rs
crates/ech_app/src/units/micro_stacks.rs
crates/ech_sim/examples/command_ux_v11_benchmark.rs
crates/ech_sim/examples/formation_movement_benchmark.rs
crates/ech_sim/examples/support/command_ux_v11.rs
crates/ech_sim/src/free_play/march_review.rs
crates/ech_sim/src/frontline.rs
crates/ech_sim/src/oob.rs
crates/ech_sim/src/relocation.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/handoff.rs
crates/ech_sim/src/state/handoff/review.rs
crates/ech_sim/src/state/handoff/tests.rs
crates/ech_sim/src/state/handoff/tests/player_orders.rs
crates/ech_sim/src/state/intelligence/observation/tests.rs
crates/ech_sim/src/state/relocation.rs
crates/ech_sim/src/state/relocation/batch.rs
crates/ech_sim/src/state/relocation/march.rs
crates/ech_sim/src/state/relocation/player_march.rs
crates/ech_sim/tests/autonomous_opponent/handoff.rs
crates/ech_sim/tests/command_reinforcement.rs
crates/ech_sim/tests/command_transitions_v11.rs
crates/ech_sim/tests/command_ux_stabilisation_movement.rs
crates/ech_sim/tests/command_ux_v11_regression.rs
docs/architecture.md
docs/command-ux-performance-v1.md
docs/command-ux-v11.md
docs/command-ux-v11-acceptance.md
docs/command-ux-v11-independent-verification.md
docs/evidence/command-ux-v11-stabilisation/checks/native.csv
docs/evidence/command-ux-v11-stabilisation/checks/opt-in.csv
docs/evidence/command-ux-v11-stabilisation/checks/pointer-observations.txt
docs/evidence/command-ux-v11-stabilisation/checks/suites.csv
docs/evidence/command-ux-v11-stabilisation/render/captures.zip
docs/evidence/command-ux-v11-stabilisation/render/memory.csv
docs/evidence/command-ux-v11-stabilisation/render/retest/captures.zip
docs/evidence/command-ux-v11-stabilisation/render/retest/memory.csv
docs/evidence/command-ux-v11-stabilisation/render/retest/summary.txt
docs/evidence/command-ux-v11-stabilisation/render/summary.txt
docs/evidence/command-ux-v11-stabilisation/sim-summary.json
docs/evidence/command-ux-v11-stabilisation/simulation.zip
docs/formation-movement-v1-1.md
docs/formation-movement-v1-2.md
docs/images/command-ux-v11/army.png
docs/images/command-ux-v11/before-hold.png
docs/images/command-ux-v11/before-multi.png
docs/images/command-ux-v11/brief.png
docs/images/command-ux-v11/browser.png
docs/images/command-ux-v11/compact.png
docs/images/command-ux-v11/held.png
docs/images/command-ux-v11/macro.png
docs/images/command-ux-v11/pending.png
docs/images/command-ux-v11/remarch.png
docs/images/command-ux-v11/review.png
docs/images/command-ux-v11/selected.png
docs/images/command-ux-v11/transfer.png
docs/images/command-ux-v11/withdraw.png
docs/live-command-handoff-v1.md
README.md
tools/analyse_command_ux_render_profile.py
tools/analyse_command_ux_v11_transition.py
tools/command_ux_native.ps1
tools/command_ux_render_profile.ps1
tools/command_ux_v11_transition_profile.ps1
```
