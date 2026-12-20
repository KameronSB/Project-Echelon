# Project Echelon · Command UX, Frontline Presentation and Performance V1

The [player guide](command-ux-performance-v1.md) contains the controls, manual smoke route and extended checks. The [simulation report](command-ux-performance-v1-simulation.md) and [renderer report](command-ux-performance-v1-rendering.md) include reproducible workloads, timing distributions, hardware, work counters, memory and limitations.

## Starting point and responsibilities

The starting checkout was clean. Local `main` and the ls-remote result for `origin/main` both pointed to `79647c94251e68bd1378289a88756d19967d5c9a`, the merged Formation Movement V1.2. Work was integrated on `Command-UX-Performance-V1`. No change to the default branch is part of this delivery.

The four requested specialists ran as GPT-6.2 Sol with high reasoning (`gpt-6.2-sol`, `high`). The model listing and accepted launches showed no fallback. Read-only audits preceded isolated detached worktrees. The lead reviewed the patches, integrated them in the development checkout, and coordinated quiet release measurements separately from builds and other graphical runs.

| Owner | Implementation and independent checks |
| --- | --- |
| A | Command shelf, effective hierarchy, compact paging, tray access and movement guidance. Reviewed B's generation guards and D's pixel and grouping changes. |
| B | Joined frontage artwork, click-through, role labels, physical observations, zoom and assignment generation guard. Reviewed A's status precedence, reference interruption and C's simulation invariants. |
| C | Release simulation, occupancy, local contact traversal, relocation IDs and participant reuse, shared passive reserve observations. Independently compared work and authority. |
| D | Release frame, layout, renderer and GPU measurements. Indexed local presence, incremental counter rows, retained images and readiness raster changes. |
| Lead | Baseline Free Play audit, contracts, integration, inspector navigation and duty controls, rejection guidance, F1, route and hierarchy overlays, coverage key placement, native probes, review fixes, old-version checks, player guide and acceptance. |

## What changed during play

The pre-edit audit exercised normal Free Play and prepared orders on the prior movement build. The prior source and merged tree were identical. Single HQ selection left the independent shelf empty. Double-click exposed the one selected Division. The frontline was a narrow coloured stroke with little indication of who was physically present.

| Interaction | Reference | Candidate |
| --- | --- | --- |
| Single physical HQ, paused | [Before](images/command-ux-performance-v1/before-hq.png) | [After](images/command-ux-performance-v1/after-hq.png) |
| Same HQ double-click, whole Division | [Before](images/command-ux-performance-v1/before-command.png) | [After](images/command-ux-performance-v1/after-command.png) |
| Reviewed move off a line | [Before](images/command-ux-performance-v1/before-release.png) | [After](images/command-ux-performance-v1/after-release.png) |

The opening shelf exposes all five independent commands at normal width. Single-slot views keep the superior available for assignment. Selecting an attached formation retains its own card and a parent link. [Inspect after withdrawal](images/command-ux-performance-v1/child.png) shows the unchanged reporting relationship. [Go to parent](images/command-ux-performance-v1/parent.png) returns to that Corps. [F1 in a compact window](images/command-ux-performance-v1/keys.png) explains selection, right-click and the duty shortcuts.

[Selected line in Tactical](images/command-ux-performance-v1/line.png) and [Macro](images/command-ux-performance-v1/macro.png) use the same joined authoritative edges. Rear ticks, chevrons, diamonds, bars, labels and the key are presentation. A stale displayed generation cannot supply admission. Staffing describes usable assigned strength and can be ample before anyone arrives. Held, incoming and empty are physical observations. When all four key positions are blocked the inspector retains the figures.

### Corrections found in review

- Restored the original opposite L-shaped selection corners, added independent pixel checks and compared all six frozen native battle captures.
- Checked that a retained stalled march without a single remaining lease cannot mask a new frontline duty. Rechecked command and parent identity at click time.
- Reproduced an unreachable Army portrait in a one-slot layout. An independent source now keeps the destination accessible. After transfer the [compact shelf](images/command-ux-performance-v1/compact.png) spends its two available links on the Army and Corps while retaining the Division card. The native probe uses either a portrait or an ancestor for left selection. Drag and right-click targets still require the physical card.
- In [Milan](images/command-ux-performance-v1/milan.png), the expanded Corps filled a page and displaced the sole Army target on the next page. Pinned that Army alongside independent sources when space permits. A right-click opened the Corps chooser. Cancel kept the exact digest and confirmation raised membership to 34 while the offensive still had 25 participants.
- Replaced the clipped two-column shortcut list with wrapping text spans after inspecting 1280 × 720 at scale 1.25. Guarded visible handoff reviews and drafts.
- Exercised the actual **Inspect → Go to parent** route before clicking the exposed rail. Checked the owner and the selected component whenever a committed topology exists. Removed the overlap between physical counter faces and the key by trying bounded alternative positions.

## Native input boundary

The Windows probes create real Bevy windows. They inject cursor, keyboard and button events before UI focus, then check the resulting selection, receipts, orders or snapshots and capture the rendered framebuffer. Fixture setup chooses cameras, initial countries, review states and screen sizes. Ordinary command admission still runs. The desktop bridge failed repeated connection attempts with Windows error 2, including after reinitialization. No physical mouse or keyboard session was certified. Tested screens and UI scales do not cover every hardware or DPI combination.

## Reproduction commands

Run in fresh PowerShell processes at the repository root. All paths below are local to the verification machine. Use new output directories for additional native captures. The development checkout uses its existing ignored Cargo configuration for debug and test artifacts. No map compiler or map rewriting step is needed.

```powershell
$root="$env:TEMP/ech-cux1-79647c9"
$env:CARGO_TARGET_DIR="$env:TEMP/Project-Echelon-build/4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:RUSTUP_TOOLCHAIN='1.98.0'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:ECH_V31_LEGACY_CHECKPOINTS="$root/checkpoints"
```

### Historical data

The five reference checkpoints use the documented pre-V3.1 revision and its capture-only patch. The historical V1 executable uses a detached checkout with a copy of the installed V3 files. The V1 run reused the warm target directory. This left historical dependencies in the first workspace test build and that attempt failed at compile time. Rebuilding the current simulation and repeating the suite resolved it. Use a separate target directory for each revision on future runs.

```powershell
git worktree add --detach "$root/history" 79647c9
$env:CARGO_TARGET_DIR="$root/hist-build"
git -C "$root/history" status --short
if(git -C "$root/history" status --porcelain){throw 'History tree not clean'}
git -C "$root/history" switch --detach 98db93279f30330aac087bc13bd3e9d2d96aafd0
if($LASTEXITCODE){exit 1}
git -C "$root/history" apply --check "E:/Project-Echelon/tools/operational_ai_v31_reference.patch"
if($LASTEXITCODE){exit 1}
git -C "$root/history" apply "E:/Project-Echelon/tools/operational_ai_v31_reference.patch"
if($LASTEXITCODE){exit 1}
Set-Location "$root/history"
$env:CARGO_PROFILE_TEST_DEBUG='0'
$env:CARGO_PROFILE_TEST_INCREMENTAL='false'
cargo test --locked --offline -p ech_sim --test operational_ai_v31 -- --ignored --exact capture_historical_free_play_checkpoints --nocapture --test-threads=1
```

```powershell
git worktree add --detach "$root/pre-v1" 40b88db0e1948129f62b2e2e4642ff36bd773e1d
if($LASTEXITCODE){exit 1}
$map="$root/pre-v1/map-generation/output/northern-italy-v3"
New-Item -ItemType Directory -Force -Path $map |Out-Null
Get-ChildItem -LiteralPath $env:ECH_V3_ASSET_DIR -File|Copy-Item -Destination $map
Get-FileHash "$map/northern_italy.echmap"
git -C "$root/pre-v1" status --short
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:CARGO_PROFILE_DEV_INCREMENTAL='false'
Set-Location "$root/pre-v1"
cargo build --locked --offline -p ech_app
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR/debug/ech_app.exe" -Destination "$root/pre-v1.exe"
$env:ECH_SAVE_DIRECTORY="$root/pre-v1-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/pre-v1-prefs"
$env:ECH_REINFORCEMENT_CAPTURE="$root/pre-v1-case"
New-Item -ItemType Directory -Force -Path $env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_REINFORCEMENT_CAPTURE|Out-Null
$env:ECH_STRATEGIC_WIDTH='1920'
$env:ECH_FREE_PLAY_SIDE='A'
$env:ECH_REINFORCEMENT_COUNTRY='A'
$env:ECH_OPPONENT_ROUTE='1'
$env:ECH_OPPONENT_RELOAD='1'
$env:ECH_FREE_PLAY_OPPONENT='1'
& "$root/pre-v1.exe" --scenario=free-play
```

### Verification matrix

The commands below include the focused iterations as well as the whole-workspace suites. The long-running cases have separate filters so the replay workers are invoked through their parent tests. The serial release tests use matching installed assets, the historical samples and independent processes. `grid-contract` output was redirected to a local log.

```powershell
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem "$root/pre-v1-saves" -Filter *.echsave | Select-Object -First 1).FullName
cargo fmt --all
rustfmt --edition 2024 crates/ech_sim/src/state/unit_duty_tests.rs
rustfmt --edition 2024 crates/ech_sim/src/state/unit_duty_tests.rs
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app attached_lower_command_retains_parent_and_card_even_on_single_slot_page
cargo test -p ech_app -- --test-threads=1 command_cards shelf roster command_lines movement::tests historical_generation_cannot reference:: parent_shortcut march_rejection frontline::tests formation_overview_local micro_stack_arrival readiness_raster selected_counter_preserves
cargo test -p ech_sim --lib -- player_orders relocation::deployment::player player_march
cargo test -p ech_app -- --test-threads=1 rapid_ relocation march_review scenario_browser_tests movement::tests selection::tests
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
cargo test -p ech_sim --test formation_movement_v12 -- --ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p ech_sim --test formation_movement_v12 -- --ignored --nocapture --test-threads=1
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo build --offline --locked -p ech_app
cargo build --offline --locked --release -p ech_app
```

### Native verification

[The runner](../tools/command_ux_native.ps1) records one exit code and log per case, isolates saves and preferences, and clears case-specific switches before the next launch. To repeat the pre-edit audit, run the five cases below on the reference debug build. Candidate captures use the full matrix.

```powershell
./tools/command_ux_native.ps1 -Binary "$root/before.exe" -OutputDirectory "$root/baseline-replay" -Cases pointer,direct-march-direct,march-release,march-join,direct-march-army-move
./tools/command_ux_native.ps1 -Binary "$root/q1.exe" -OutputDirectory "$root/q1" -Cases uxline,ux,march-release
./tools/command_ux_native.ps1 -Binary "$root/q1.exe" -OutputDirectory "$root/early" -Cases direct-march-direct,direct-march-army-move,hostile-click,direct-march-advance,direct-march-release,direct-march-join
./tools/command_ux_native.ps1 -Binary "$root/q1.exe" -OutputDirectory "$root/all" -Cases pointer,mission,recovery,local-small,human-A,human-B,rapidA,rapidB,handoffA,handoffB,direct-march-regiment,direct-march-organic,direct-march-brigade,browser,stack,legacy,march-full,march-duty,march-join,march-army-move,march-advance,march-partial,march-load,march-two,weak,reserve,reinforce,contact,advantage-large,inspect,reduce,reconnect,sectors,ai-a,ai-b,small,transfer,continued,stalled,pending
./tools/command_ux_native.ps1 -Binary "$root/q2.exe" -OutputDirectory "$root/try2" -Cases legacy,march-advance,handoffB
./tools/command_ux_native.ps1 -Binary "$root/before.exe" -OutputDirectory "$root/referencelegacy" -Cases legacy,march-advance
./tools/command_ux_native.ps1 -Binary "$root/q3.exe" -OutputDirectory "$root/try3" -Cases transfer,handoffB,rapidB,uxline,handoffA,rapidA,march-advance,pointer,legacy
```

The q1 binary was the first integrated debug app. The q2 build added the compact ancestor links, then q3 added the sole-root paging fix. Each is a copy of `$env:CARGO_TARGET_DIR/debug/ech_app.exe` made after the respective build. For a single fresh replay, pass the current binary and a new output directory without `-Cases`. The default selects all 49 cases.

For the explicit Cargo launch, use an isolated paused opening with a native screenshot and automatic exit.

```powershell
$env:ECH_FRONTAGE_REVIEW='march-release'
$env:ECH_MARCH_REVIEW_CAPTURE="$root/run-app"
$env:ECH_STRATEGIC_WIDTH='1920'
New-Item -ItemType Directory -Force -Path $env:ECH_MARCH_REVIEW_CAPTURE | Out-Null
cargo run -p ech_app -- --scenario=free-play --faction=A
```

## Final checks

| Check | Observed result |
| --- | --- |
| Formatting | Cargo formatting passed. The direct check initially found an included duty test file. Formatted that file with Rust 2024 rustfmt and repeated the check on all 39 unique Rust includes. |
| Workspace | All targets checked and strict all-feature Clippy passed. Debug and release app builds completed. The release binary still reports 31 warnings, largely unused debug-probe helpers in the release configuration. The strict command above checks the default development profile. |
| Standard tests | 1,886 passed across 44 binaries. Zero failures. The 115 ignored entries comprise 101 standalone opt-in tests, 13 subprocess workers and one historical capture entry point. |
| Focused tests | Macro 34, overview 23, command and presentation 143, movement and selection 106, simulation player movement 17. These overlap the standard totals. The compact ancestor test also passed separately. |
| Opt-in tests | All 101 standalone names accounted for. The workspace batch, supply endurance, five UI measurements, V1.2 debug and release, long opponent, frontage and independent replay batches passed. The worker names belong to parent tests. Historical capture ran in the detached reference. |
| Saves | The policy 1 opponent save reloaded at tick 96. The policy 2 restart reloaded at tick 223. Five pre-V3.1 snapshots replayed in fresh processes, including both sides and pending reviews. V3.1 force estimates, containment, reconnection, recovery, delayed attacks, grants and paused takeover passed. |
| Formation movement | Direct and queued movement, hostile Advance, automatic facing, Corps and Army movement, departure from duty or reserve, partial assembly, cancellation and member changes passed. Independent assignments, temporary loans and existing battle groups include fresh-process continuation. |
| Tools | Mapgen help, grid contract and validation completed. 2,230 cells, 16 parents and 247 canonical river edges. The installed package retains its warning for 66 unresolved candidate sides. Mandatory Po topology is complete. No terrain was regenerated. |
| Native | [Per-case exit codes](evidence/command-ux-performance-v1/integrated/native.csv) show 49 successful final results across the integrated builds. The first sweep passed 45. The final nine-case retest covered all four earlier failures plus the nearby assignment, drill-down and movement flows. Explicit Cargo launch opened the requested paused Free Play review at tick 0 and exited successfully. |

The initial paused Advance capture reported an unpaused clock once. The legacy Brigade sequence missed the first double-click twice during concurrent verification. Both passed in the reference recheck and on the final integrated executable. The latter completed the Brigade sequence through cancellation in motion, retained manual override and stalled-plan inspection. No cause was isolated for the intermittent failures. No timing threshold, order rule or expected result was relaxed.

## Integrated release comparison

The comparison below includes command controls, frontage art, simulation and renderer changes together. It uses the instrumented reference described in the [renderer report](command-ux-performance-v1-rendering.md). After builds and native checks finished, the fixed workload ran in reference, integrated, integrated, reference order. A separate dense battle run checks the integrated build against the normal simulation. The isolated renderer report provides paired battle timings and GPU query runs.

```powershell
$ErrorActionPreference = 'Stop'
$assets = $env:ECH_V3_ASSET_DIR
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR/release/ech_app.exe" -Destination "$root/integrated.exe"
$room = @('manual','milan','dual')
$tools = './tools/command_ux_render_profile.ps1'
& $tools -Executable "$root/d-baseline.exe" -OutputDirectory "$root/reference-1" -MapDirectory $assets -Cases $room
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/integrated-1" -MapDirectory $assets -Cases $room
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/integrated-2" -MapDirectory $assets -Cases $room
& $tools -Executable "$root/d-baseline.exe" -OutputDirectory "$root/reference-2" -MapDirectory $assets -Cases $room
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/integrated-battle" -MapDirectory $assets -Cases battle
python tools/analyse_command_ux_render_profile.py "$root/reference-1" "$root/integrated-1" "$root/integrated-2" "$root/reference-2" "$root/integrated-battle" | Set-Content -Encoding UTF8 "$root/integrated-summary.txt"
if($LASTEXITCODE){exit 1}
```

The original analyzer rejected the first dual reference. Its clock had advanced during warmup and its recorded interval delivered 268 ticks. All four dual captures from that series were excluded. The whole dual series was repeated in the same order with the same executables. No manual or Milan captures were replaced.

```powershell
$ErrorActionPreference='Stop'
$assets=$env:ECH_V3_ASSET_DIR
$tools='./tools/command_ux_render_profile.ps1'
& $tools -Executable "$root/d-baseline.exe" -OutputDirectory "$root/ref-dual-1" -MapDirectory $assets -Cases dual
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/int-dual-1" -MapDirectory $assets -Cases dual
& $tools -Executable "$root/integrated.exe" -OutputDirectory "$root/int-dual-2" -MapDirectory $assets -Cases dual
& $tools -Executable "$root/d-baseline.exe" -OutputDirectory "$root/ref-dual-2" -MapDirectory $assets -Cases dual
python tools/analyse_command_ux_render_profile.py "$root/ref-dual-1" "$root/int-dual-1" "$root/int-dual-2" "$root/ref-dual-2" *> "$root/dual-check.txt"
```

In the published archive, each run directory combines the original manual and Milan subdirectories with the corresponding repeated dual capture and memory row. The old and replacement run metadata matched byte for byte. All comparisons below use the accepted files.

All 12 captures have 600 frames, including 240 running frames and 240 delivered ticks apiece. Each workload matched the reference start and end authority digests and final tick in every run. The table pools only the two running phases per build and workload (480 frames and 480 ticks). Each timing cell gives median / p95 / p99 / maximum in milliseconds. Percentiles use nearest rank. Frame intervals include waiting between frames. CPU is mean total process CPU seconds across the two runs, including startup and warmup. Working set is the higher whole-process peak of the pair.

| Position | Build | Frame interval (ms) | Simulation tick (ms) | Peak MiB | CPU s |
| --- | --- | --- | --- | ---: | ---: |
| manual | Reference | 4.784 / 5.609 / 6.912 / 8.158 | 0.010 / 0.090 / 0.111 / 1.886 | 670.5 | 24.33 |
| manual | Integrated | 4.755 / 5.339 / 5.982 / 7.559 | 0.008 / 0.085 / 0.110 / 2.071 | 676.7 | 24.81 |
| milan | Reference | 7.070 / 14.483 / 16.817 / 17.896 | 1.837 / 6.442 / 8.311 / 10.566 | 710.9 | 26.24 |
| milan | Integrated | 7.526 / 13.340 / 15.041 / 16.024 | 1.841 / 5.011 / 6.636 / 7.250 | 842.2 | 25.74 |
| dual | Reference | 8.674 / 14.339 / 16.878 / 17.561 | 2.381 / 6.256 / 8.670 / 9.979 | 670.5 | 26.75 |
| dual | Integrated | 8.686 / 13.193 / 14.984 / 16.148 | 2.333 / 5.029 / 7.187 / 8.231 | 799.5 | 25.62 |

The integrated build reduced running frame p95 by 4.8% in manual Free Play, 7.9% in Milan and 8.0% in the two-pocket position. Milan and dual tick p95 decreased by 22.2% and 19.6%. Every captured frame delivered the intended number of ticks. Backlog and discarded tick time stayed at zero. The recorded simulation work counters matched at both boundaries in all four runs of each position.

There were costs. Milan's frame median rose 6.4%, the dual median edged up 0.1%, and manual maximum tick time increased from 1.886 to 2.071 ms. The largest process working set increased by 131.3 MiB in Milan and 129.0 MiB in dual. Both runs showed an increase in these positions, including in sampled private bytes. The isolated counter optimization did not reproduce that pattern. The integrated app retained 74 more entities per scene and two more visible frontage layers in each active position. Entity counts stayed constant from start to finish. These observations do not identify the source of the additional memory or establish a long-session bound. Profile allocation lifetimes and renderer buffers before drawing conclusions about memory savings.

The largest measured speedup is confined to the dispersed 1,000-cell presence calculation. The [measured hotspot and renderer limits](command-ux-performance-v1-rendering.md) and [mixed march maximum-time regression](command-ux-performance-v1-simulation.md) matter when interpreting the gains. These data support smaller frame and tick tails in specific workloads. They do not support a tenfold whole-game claim.

The [full phase comparison](evidence/command-ux-performance-v1/integrated/summary.txt) includes idle, pan, browser and running phases, main schedule, Update, PostUpdate, projection costs and image writes. The [process samples](evidence/command-ux-performance-v1/integrated/memory.csv) include private bytes. The [capture archive](evidence/command-ux-performance-v1/integrated/captures.zip) contains the timing rows, metadata, binary and map hashes and battle summaries. User-specific temporary directory prefixes are redacted. CSV inputs are byte-identical to the collected files. Extract the archive and run the analysis command on the five named directories to repeat the checks.

The controlled frame input keeps the number of ticks equal. It does not measure maximum sustainable game speed. The six integrated real-time dense battle cases each delivered five ticks with matching authority. The paired GPU measurements in the renderer report are scoped to the isolated changes. Native diagnostics provided Vulkan pass timings and shader invocation counts. Exact draw calls and a separate GPU-memory breakdown were unavailable. The simulation comparison includes allocation counts, requested bytes, routes, queues and work counters. No parallel scheduling, macro routing, reduced workload, change of save format or gameplay rule was needed.

### Check the accepted captures and branch

Extract the archive in a fresh directory. This check was repeated from the published file contents, with a local temporary directory for the extracted data. The analyzer reproduced every phase and digest in `summary.txt`.

```powershell
$evidence='docs/evidence/command-ux-performance-v1/integrated'
Expand-Archive -LiteralPath "$evidence/captures.zip" -DestinationPath "$root/replay"
python tools/analyse_command_ux_render_profile.py "$root/replay/reference-1" "$root/replay/integrated-1" "$root/replay/integrated-2" "$root/replay/reference-2" "$root/replay/integrated-battle"
git -c core.safecrlf=false diff --check 79647c9
git status --short --branch
git -c http.sslBackend=schannel push -u origin Command-UX-Performance-V1
git -c http.sslBackend=schannel ls-remote --heads origin main Command-UX-Performance-V1
git rev-parse HEAD
git rev-list --left-right --count HEAD...origin/Command-UX-Performance-V1
git rev-parse main
```

## Changed files

The development branch changes 95 files relative to `79647c9`. Each path below is relative to the repository root.

```text
.gitattributes
crates/ech_app/src/clock/receipts.rs
crates/ech_app/src/command_cards.rs
crates/ech_app/src/command_cards/assignment.rs
crates/ech_app/src/command_cards/model.rs
crates/ech_app/src/command_cards/tests.rs
crates/ech_app/src/command_lines.rs
crates/ech_app/src/command_tray.rs
crates/ech_app/src/counter_style.rs
crates/ech_app/src/frontline.rs
crates/ech_app/src/frontline/army_sectors.rs
crates/ech_app/src/frontline/style.rs
crates/ech_app/src/frontline_integrity_tests.rs
crates/ech_app/src/hud.rs
crates/ech_app/src/hud/reference.rs
crates/ech_app/src/hud/strategic/reinforcement_probe.rs
crates/ech_app/src/macro_units.rs
crates/ech_app/src/movement.rs
crates/ech_app/src/oob_panel.rs
crates/ech_app/src/operational_ui.rs
crates/ech_app/src/operational_ui/dossier.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/rapid.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/relocation_probe/march.rs
crates/ech_app/src/timing_capture.rs
crates/ech_app/src/toolbar.rs
crates/ech_app/src/units/micro_stacks.rs
crates/ech_sim/examples/command_ux_sim_congestion.rs
crates/ech_sim/examples/formation_movement_benchmark.rs
crates/ech_sim/src/contact.rs
crates/ech_sim/src/frontline.rs
crates/ech_sim/src/frontline/continuation.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/relocation.rs
crates/ech_sim/src/state/relocation/tests.rs
crates/ech_sim/src/state/unit_duty.rs
crates/ech_sim/src/state/unit_duty_tests.rs
docs/architecture.md
docs/command-input-compatibility-v1.md
docs/command-ux-performance-v1.md
docs/command-ux-performance-v1-acceptance.md
docs/command-ux-performance-v1-rendering.md
docs/command-ux-performance-v1-simulation.md
docs/evidence/command-ux-performance-v1/integrated/captures.zip
docs/evidence/command-ux-performance-v1/integrated/memory.csv
docs/evidence/command-ux-performance-v1/integrated/native.csv
docs/evidence/command-ux-performance-v1/integrated/summary.txt
docs/evidence/command-ux-performance-v1/render/battle-1920-open-identical.png
docs/evidence/command-ux-performance-v1/render/battle-candidate-a-summary.csv
docs/evidence/command-ux-performance-v1/render/battle-native-pixel-hashes.csv
docs/evidence/command-ux-performance-v1/render/battle-reference-a-summary.csv
docs/evidence/command-ux-performance-v1/render/gpu-candidate-memory.csv
docs/evidence/command-ux-performance-v1/render/gpu-reference-memory.csv
docs/evidence/command-ux-performance-v1/render/local-presence-candidate-a.csv
docs/evidence/command-ux-performance-v1/render/local-presence-candidate-b.csv
docs/evidence/command-ux-performance-v1/render/local-presence-reference-a.csv
docs/evidence/command-ux-performance-v1/render/local-presence-reference-b.csv
docs/evidence/command-ux-performance-v1/render/native-captures.zip
docs/evidence/command-ux-performance-v1/render/paired-summary.txt
docs/evidence/command-ux-performance-v1/render/reference-instrumentation.patch
docs/evidence/command-ux-performance-v1/render/room-candidate-a-memory.csv
docs/evidence/command-ux-performance-v1/render/room-reference-a-memory.csv
docs/evidence/command-ux-performance-v1/sim/alloc-candidate.json
docs/evidence/command-ux-performance-v1/sim/alloc-reference.json
docs/evidence/command-ux-performance-v1/sim/comparison-a.json
docs/evidence/command-ux-performance-v1/sim/comparison-b.json
docs/images/command-ux-performance-v1/after-command.png
docs/images/command-ux-performance-v1/after-hq.png
docs/images/command-ux-performance-v1/after-release.png
docs/images/command-ux-performance-v1/before-command.png
docs/images/command-ux-performance-v1/before-hq.png
docs/images/command-ux-performance-v1/before-release.png
docs/images/command-ux-performance-v1/child.png
docs/images/command-ux-performance-v1/command.png
docs/images/command-ux-performance-v1/compact.png
docs/images/command-ux-performance-v1/contain.png
docs/images/command-ux-performance-v1/force.png
docs/images/command-ux-performance-v1/keys.png
docs/images/command-ux-performance-v1/line.png
docs/images/command-ux-performance-v1/macro.png
docs/images/command-ux-performance-v1/march.png
docs/images/command-ux-performance-v1/milan.png
docs/images/command-ux-performance-v1/parent.png
docs/images/command-ux-performance-v1/recovery.png
README.md
tools/analyse_command_ux_render_profile.py
tools/command_ux_local_presence_profile.py
tools/command_ux_native.ps1
tools/command_ux_render_profile.ps1
tools/command_ux_sim_compare.py
tools/command_ux_sim_profile.ps1
```
