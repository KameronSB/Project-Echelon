# Project Echelon · Operational AI V3 acceptance

[Playable walkthrough and screenshots](operational-ai-v3.md) · [Headless measurements, work counters and replay traces](operational-ai-v3-verification.md) · [Commands](#commands-used) · [Changed files](#changed-files)

## Integration

Baseline `main` and `origin/main` both resolved to `8f086614c5d7fb2250bbaf495915d0c188cfa646`. The remote had no head named `Operational-AI-V3-Multi-Front-Command` at setup. The clean checkout switched to that branch. Four specialists began with read-only audits, then worked from that base in detached worktrees under `target/ai3`. The primary agent integrated the owned changes, resolved shared contracts and retained acceptance and publication responsibility. There was no nested delegation.

| Contributor | Work |
| --- | --- |
| A · Authority | Exact-edge missions, membership protection, movement and combat ownership, Army scope eligibility, topology, V12 and storage tests |
| B · Recovery | Milan diagnosis, command admission, friendly transit, commander permissions, national review and defensive duty exclusion |
| C · Presentation | Operations reviews, controls, status and receipts, eligibility, highlighting and native pointer routes |
| D · Independent verification | Installed-map tests, independent-process replay, paired baseline and candidate profiles, legacy checks, integrated review |
| Primary | Integration, new openings and host selection, simultaneous missions, Army boundary and adaptive replay tests, route optimisation, native runs, verification and documentation |

The model catalogue listed `gpt-6.2-sol` with `high` effort. Each of the four explicit requests was accepted with those parameters. No fallback was reported by the launcher. The available live agent list gives status without the serving model or effort. One worker described its context as inherited GPT-6. The effective serving configuration could not be independently attested.

Independent review identified two ownership problems during integration. A secondary merger needed a persistent reassignment requirement across later projections. A combat advance needed to check that the mission still owned the exact contact in the same tick. Both checks were added. The final pass also corrected the northern review test's assumption about the number of Corps. No new crates, terrain edits, scenario identities or save migrations were needed for existing files.

## Acceptance observations

* **Milan** retained the original tick-384 digest, capacity and failed-contact evidence. An initial attempt to search only the original narrow lane correctly found no alternative. The admitted amendment now allows a bounded friendly detour. The native route confirmed movement or engagement by tick 390 and the integration test checked 1027's new position by tick 408. The test kept the prior failure and original objectives. Both a foreign request and a tampered coordinate were refused.
* **Missions** completed through actual movement at Milan and through reconnection when B reached the bridge. The defended-contact unit test staged two mission attackers and a separate manual attacker in the shared combat. Releasing the mission withdrew its two members and left the unrelated participant engaged. No defended Milan pocket was produced by the attempted B orders. The playable example is explicitly a vacant hostile pocket.
* **Command changes** passed manual override and stale revision checks. Cancelling a transfer preserved the native digest. Confirming it added nine Battalions to the command while the offensive still had its original 25. The pending route exercised transfer, Battalion return, relocation, save and reload of a pending handoff, and cancellation. Legacy battle groups, loans, protective duties and administrative membership were included in the regression runs.
* **AI** had one active grant at a time. The six-day V3 runs recorded 42 reviews, nine submissions and 56 combat ticks for B, and 44 reviews, nine submissions and 158 combat ticks for A. Both used an independent Division. The two original 2,880-tick campaign paths retained 230 reviews and eight submissions, and 123 reviews and 13 submissions, with one submission maximum per tick and no backlog. The legacy sample and the manual inactive path also ran.
* **Native acceptance** exercised 16 routes on the integrated Windows build, including the same assignment, cancellation, eligibility, confirmation and release flow at 1920×1080 / 1.0 and 1280×720 / 0.85. The Country B roster and Operations route used 1920 pixels / 1.15. Both AI header routes read the expected side and deadline. Native checks also inspected active reduction, reconnection and detached front highlights, browser entry, sector paging and the original stall.
* **Live reload and takeover** initially encountered a V2-only probe assumption about two Corps. The revised probe asserts the policy-specific roster and first contact. Each side saved in combat, reloaded identical authority and took over at tick 137 with the independent mission active. [Native battle](images/operational-ai-v3/live-battle.png)

| AI | First live battle tick | Matching digest before and after loading |
| --- | ---: | --- |
| B | 96 | `e8bf17cb9561631cb4add32ed9a9de5b0dbb9609a2693203d31cd5a2d2177de1` |
| A | 57 | `6467d70da76e00425e87b308fb40d3545fa85bb3f4b7aff1f7daf6b317ac87d5` |

## Verification results

* Formatting and the direct Rust 2024 checks on 39 `include!` files passed. Workspace check, strict all-feature Clippy and 1,806 standard tests passed. The release build emitted the same 31 warnings as the verified base, mostly unused probe helpers. No warning allowance was used in the integrated Clippy gate.
* Of 100 ignored entries, 12 are subprocess workers. All 88 parent tests passed across the 72-test general opt-in run, one supply test, five UI measurements, seven release campaign tests and three release frontage profiles. Counts exclude worker output and focused repeats. The browser test also passed separately after correcting the one-Corps northern case. The operating system, native Bevy renderer and installed map were Windows x86-64, Bevy 0.20.0 and Northern Italy V3. Rust was 1.98.0.
* The focused macro and overview filters passed 32 and 22 tests. Map contracts, grid and the existing V3 package validated. The 66 unresolved candidate river sides remain. Mandatory Po topology passed. No map assets were regenerated.
* Both legacy and current campaign tests exercised the existing command and load boundaries. All three legacy scenario files matched again using the final source. The [paired report](operational-ai-v3-verification.md) covers common authority traces, changed work, peak memory, simultaneous pockets and the attribution of the Rejoin spike.

## Release frame delivery

The native renderer ran at 1920×1080 and scale 1.0 with the installed Northern Italy V3 data. Each launch warmed up for five seconds, then recorded 60 frames paused, 60 panning, 60 searching the OOB and 60 at Speed 4 (32 requested simulation ticks per second). The inputs and starting ticks match for each opening. Frame time affects how many ticks actually run, so individual tick comparisons come from the [headless profile](operational-ai-v3-verification.md). The capture measures frame starts and the Bevy First-to-Last schedule on this PC. It does not measure display scanout or establish a low-spec guarantee.

Each timing group below is **median / p95 / p99 / maximum** in milliseconds using the middle-pair median and nearest-rank percentiles. With 60 frames the p99 is the maximum. The final comparison had no competing builds, tests or grid log readers. Intervals are start to start. The schedule omits time outside First to Last.

### Speed 4, final pair

| Opening and build | Frame interval, ms | First to Last, ms | Ticks delivered | Longest tick batch, ms |
| --- | ---: | ---: | ---: | ---: |
| Manual V2.1 | 6.24 / 6.71 / 7.01 / 7.01 | 2.78 / 3.82 / 5.40 / 5.40 | 12 | 1.84 |
| Manual V3 | 6.23 / 6.53 / 6.61 / 6.61 | 2.73 / 3.25 / 5.24 / 5.24 | 11 | 1.79 |
| Milan V2.1 | 6.04 / 11.39 / 14.03 / 14.03 | 2.99 / 9.55 / 12.90 / 12.90 | 11 | 8.36 |
| Milan V3 | 6.04 / 11.50 / 12.88 / 12.88 | 3.20 / 10.02 / 10.33 / 10.33 | 11 | 5.40 |
| Rejoin V2.1 | 5.96 / 12.76 / 15.15 / 15.15 | 3.16 / 10.16 / 12.84 / 12.84 | 11 | 8.45 |
| Rejoin V3 | 5.99 / 11.86 / 14.12 / 14.12 | 3.15 / 10.01 / 11.80 / 11.80 | 11 | 5.49 |

Both active scenes ran from tick 102 through 113. Rejoin's p95 fell from 12.76 to 11.86 ms and the worst frame interval fell from 15.15 to 14.12 ms. Milan's p95 rose from 11.39 to 11.50 ms while its maximum fell from 14.03 to 12.88 ms. Manual advanced one fewer tick. All captures had zero tick backlog and zero discarded accumulator time.

**Speed 4 still has visible pacing risk.** On both active fronts, frames that run a tick are followed by a longer interval than frames without a tick. The table gives median interval in ms and sample count, classified by the previous frame within the phase. The last frame contributes no following interval. The similar medians before and after show that reducing the most expensive searches left a recurring difference of roughly 4–5 ms. No clock rate, catch-up or rendering policy was changed. These short native windows do not reach the headless Rejoin spikes at ticks 154 and 182.

| Scene | Following a tick | Following a frame with no ticks |
| --- | ---: | ---: |
| Manual V2.1 | 6.52 (11) | 6.18 (48) |
| Manual V3 | 6.29 (11) | 6.22 (48) |
| Milan V2.1 | 10.10 (11) | 5.62 (48) |
| Milan V3 | 10.14 (11) | 5.70 (48) |
| Rejoin V2.1 | 10.40 (11) | 5.75 (48) |
| Rejoin V3 | 10.50 (11) | 5.66 (48) |

### Other phases, final pair

These values are frame intervals in ms.

| Scene | Paused | Pan | OOB search |
| --- | ---: | ---: | ---: |
| Manual V2.1 | 6.26 / 6.52 / 7.13 / 7.13 | 6.26 / 6.71 / 6.97 / 6.97 | 6.24 / 6.97 / 7.31 / 7.31 |
| Manual V3 | 6.26 / 6.60 / 6.81 / 6.81 | 6.28 / 6.63 / 7.18 / 7.18 | 6.22 / 6.90 / 7.43 / 7.43 |
| Milan V2.1 | 6.23 / 6.45 / 6.59 / 6.59 | 6.27 / 7.10 / 7.97 / 7.97 | 6.25 / 6.60 / 7.72 / 7.72 |
| Milan V3 | 6.25 / 6.59 / 6.84 / 6.84 | 6.23 / 7.10 / 8.08 / 8.08 | 6.26 / 6.99 / 8.05 / 8.05 |
| Rejoin V2.1 | 6.24 / 6.46 / 7.16 / 7.16 | 6.24 / 7.27 / 8.23 / 8.23 | 6.23 / 7.00 / 7.19 / 7.19 |
| Rejoin V3 | 6.25 / 6.60 / 7.57 / 7.57 | 6.26 / 6.89 / 8.08 / 8.08 | 6.24 / 6.87 / 8.20 / 8.20 |

### Other release samples

The V3-only openings exercise simultaneous pockets, contested reconnection and the revised approach. Each contributes 60 Speed 4 frames. These samples have no equivalent baseline start.

| Opening and build | Frame interval, ms | First to Last, ms | Ticks delivered | Longest tick batch, ms |
| --- | ---: | ---: | ---: | ---: |
| Dual | 6.11 / 8.77 / 14.88 / 14.88 | 3.03 / 7.96 / 13.36 / 13.36 | 12 | 8.14 |
| Reconnect | 6.14 / 12.15 / 14.64 / 14.64 | 2.95 / 10.34 / 12.27 / 12.27 | 11 | 6.52 |
| Recover | 6.19 / 7.12 / 8.08 / 8.08 | 3.07 / 6.03 / 7.50 / 7.50 | 12 | 3.32 |

For transparency, here are the two earlier Speed 4 passes pooled per build (120 frames per row). Some launches overlapped two PowerShell processes reading the already completed grid validator's long output line. The readers were stopped and the validator reran successfully with direct JSON output. The final pair above is the cleaner comparison.

| Opening and build | Frame interval, ms | First to Last, ms | Ticks delivered | Longest tick batch, ms |
| --- | ---: | ---: | ---: | ---: |
| Manual V2.1 | 6.23 / 6.91 / 7.13 / 8.76 | 3.26 / 4.62 / 5.89 / 8.00 | 22 | 2.32 |
| Manual V3 | 6.25 / 6.65 / 7.08 / 8.85 | 2.91 / 4.35 / 5.62 / 8.36 | 22 | 4.74 |
| Milan V2.1 | 6.04 / 13.56 / 15.29 / 16.52 | 4.23 / 11.54 / 14.05 / 15.21 | 24 | 9.42 |
| Milan V3 | 5.85 / 12.37 / 13.08 / 13.13 | 3.52 / 10.40 / 10.93 / 11.46 | 23 | 6.21 |
| Rejoin V2.1 | 5.99 / 14.17 / 16.25 / 16.89 | 4.24 / 11.25 / 13.86 / 14.89 | 25 | 9.30 |
| Rejoin V3 | 5.90 / 12.55 / 14.63 / 15.39 | 3.50 / 10.61 / 12.46 / 12.75 | 23 | 5.92 |

## Commands used

Run from the repository root in Windows PowerShell. The app used an installed external map and cached locked dependencies. Test artifacts, HUD preferences, save slots, build output and probe logs were isolated from the normal game. The paths below reproduce this checkout. Use a fresh output root for a repeat. Standard output and errors were redirected to separate logs for each command. Map checks used the existing package without regenerating assets.

```powershell
$root="E:/Project-Echelon/target/ai3"
$env:CARGO_TARGET_DIR='E:/Project-Echelon/target/v21/build'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:CARGO_NET_OFFLINE='true'
New-Item -ItemType Directory -Force -Path $env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_TEST_ARTIFACT_DIRECTORY | Out-Null
cargo fmt --all
rustfmt --edition 2024 crates/ech_sim/src/state/army_boundary_tests.rs
rustfmt --edition 2024 crates/ech_app/src/hud/strategic/reinforcement_probe/opponent.rs
rustfmt --edition 2024 crates/ech_app/src/scenario_browser_tests.rs
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"include count $($files.Count)"
rustfmt --edition 2024 --check $files
if($LASTEXITCODE) { exit $LASTEXITCODE }
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo build -p ech_app --offline --locked
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR/debug/ech_app.exe" -Destination "$root/probe4.exe"
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo run -p ech_mapgen --locked -- grid-contract > "$root/grid-final.json"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName
cargo test --release --locked --offline -p ech_sim --test autonomous_opponent -- --ignored --nocapture --test-threads=1
cargo build --locked --offline --release -p ech_app
Copy-Item -LiteralPath "$env:CARGO_TARGET_DIR/release/ech_app.exe" -Destination "$root/after.exe"
cargo test -p ech_app gameplay_review_pauses_every_opening -- --ignored --test-threads=1
cargo build --offline --locked --release -p ech_sim --example v3_playable_benchmark
& "$env:CARGO_TARGET_DIR/release/examples/v3_playable_benchmark.exe" --ticks=600 --repeats=3 "--output=$root/legacy-final"
$legacyTraces=Get-ChildItem "$root/legacy-final" -Filter '*authority-digests.json'
if ($legacyTraces.Count -ne 3){ throw "Expected 3 traces" }
foreach($trace in $legacyTraces) {
    $old=Get-FileHash -LiteralPath "$root/headless-baseline/legacy/$($trace.Name)"
    $new=Get-FileHash -LiteralPath $trace.FullName
    if($old.Hash -ne $new.Hash){throw $trace.Name}
    "$($trace.Name) $($new.Hash)"
}
git diff --check
git diff 8f086614c5d7fb2250bbaf495915d0c188cfa646 --check
```

The SHA-256 comparison uses the reference files from the [paired baseline procedure](operational-ai-v3-verification.md#reproduction). The last workspace rerun used `$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/recheck"`. The V1 opponent sample was the local `Opponent B 10028.echsave`. It is optional on another machine. See the [independent verification report](operational-ai-v3-verification.md) for the exact simulation profiling, legacy and subprocess commands.

### Native input

The native Windows probes use the regular Bevy window and renderer, injecting cursor positions and button state before UI focus. They exercise actual widgets, scrolling and command admission. They do not certify a hardware mouse, other platforms or every resolution. Each executable is a copy of the build for the stated pass. The first integrated run used `probe3.exe`. The final run used `probe4.exe` after the policy-specific takeover check was added. For a fresh run, copy the debug executable to the desired name, use an empty capture directory, and run the following in a fresh shell with the environment above.

```powershell
function Invoke-EchelonReview([string]$caseName,[string]$key,[string]$route,[string]$side,[string]$width,[string]$scale) {
    $name="$probe-$caseName"
    $path="$root/$name"
    $env:ECH_SAVE_DIRECTORY="$path-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$path-prefs"
    New-Item -ItemType Directory -Force -Path $path,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $env:ECH_STRATEGIC_WIDTH=$width
    $env:ECH_REINFORCEMENT_SCALE=$scale
    $env:ECH_FRONTAGE_REVIEW=$key
    $env:ECH_FREE_PLAY_SIDE=$side
    $env:ECH_REINFORCEMENT_COUNTRY=$side
    $env:ECH_OPERATIONAL_V3_ROUTE=$route
    $env:ECH_OPERATIONAL_V3_REQUIRE_SUCCESS='1'
    $env:ECH_FREE_PLAY_OPPONENT=if($key -in 'adaptive','coordination','choice','recapture','counter' -or $caseName -like 'takeover-*'){'1'}else{$null}
    $env:ECH_REINFORCEMENT_CAPTURE=if($caseName -ne 'browser'){$path}else{$null}
    $env:ECH_REVIEW_BROWSER_CAPTURE=if($caseName -eq 'browser'){$path}else{$null}
    $env:ECH_OPPONENT_ROUTE=if($caseName -like 'takeover-*'){'1'}else{$null}
    $env:ECH_OPPONENT_RELOAD=$env:ECH_OPPONENT_ROUTE
    $env:ECH_MILAN_TRANSFER_REVIEW=if($caseName -eq 'transfer'){'1'}else{$null}
    $env:ECH_HANDOFF_ROUTE=if($caseName -eq 'pending'){'1'}else{$null}
    $env:ECH_HANDOFF_PENDING=$env:ECH_HANDOFF_ROUTE
    $gameArgs=if($caseName -eq 'browser'){@()}else{@('--scenario=free-play',"--faction=$side")}
    & "$root/$probe.exe" @gameArgs *> "$path.log"
    $code=$LASTEXITCODE
    "$name exit=$code" | Tee-Object -FilePath "$root/$probe-results.txt" -Append
    Get-Content "$path.log" -Tail 8
}

$probe='probe4'
Invoke-EchelonReview takeover-a '' '' A 1920 1
Invoke-EchelonReview takeover-b '' '' B 1920 1
Invoke-EchelonReview mission contain mission A 1920 1
Invoke-EchelonReview recovery stalled recovery A 1920 1
Invoke-EchelonReview inspect adaptive inspect B 1920 1.15
Invoke-EchelonReview reduce reduce mission-state A 1920 1
Invoke-EchelonReview reconnect reconnect mission-state A 1920 1
Invoke-EchelonReview sectors sectors mission-state A 1920 1
Invoke-EchelonReview ai-a adaptive adaptive B 1920 1
Invoke-EchelonReview ai-b adaptive adaptive A 1920 1
Invoke-EchelonReview small contain mission A 1280 0.85
Invoke-EchelonReview browser '' '' A 1920 1
Invoke-EchelonReview transfer milan '' A 1920 1
Invoke-EchelonReview continued continued '' A 1920 1
Invoke-EchelonReview stalled stalled '' A 1920 1
Invoke-EchelonReview pending '' '' A 1920 1
```

The [gallery](operational-ai-v3.md) uses unedited renderer captures converted from P6 to PNG. The native browser probe opens Gameplay review then starts the original Milan row. The opt-in browser test constructs every row, verifies country, pause state and host policy and returns to ordinary Free Play.

### Release frame runs

Before editing the verified base, the command was `cargo build --locked --offline --release -p ech_app`. The executable was copied to `$root/before.exe`. The candidate copy is `$root/after.exe`. Each run has a fresh save and preferences directory. Use a new PowerShell session with the common environment so no pointer probe or opponent flag is present. For the initial base run, set `$phase='before'` and run the three-scene loop below once with `$pass=1`. The remaining runs used this sequence. The final pair (suffix 3) was recorded after the grid log readers exited.

```powershell
$sequence=0
foreach($phase in 'after','after','before') {
    $pass=if($sequence){2}else{1}
    $sequence=1
    $env:ECH_TIMING_AUTOSTART='1'
    $env:ECH_ROOM_BENCH='1'
    $env:ECH_STRATEGIC_WIDTH='1920'
    foreach($scene in 'manual','milan','rejoin') {
        if(Get-Process -Name rustc -ErrorAction SilentlyContinue){throw 'Build in progress'}
        $name=if($pass -eq 1){"frames-$phase-$scene"}else{"frames-$phase-2-$scene"}
        $env:ECH_FRONTAGE_REVIEW=if($scene -eq 'manual'){$null}else{$scene}
        $env:ECH_TIMING_CAPTURE="$root/$name"
        $env:ECH_SAVE_DIRECTORY="$root/$name-saves"
        $env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
        New-Item -ItemType Directory -Force -Path $env:ECH_TIMING_CAPTURE,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
        & "$root/$phase.exe" --scenario=free-play *> "$root/$name.log"
        Get-Content "$root/$name.log" -Tail 5
        if($LASTEXITCODE){exit $LASTEXITCODE}
    }
}
$phase='after'
$env:ECH_TIMING_AUTOSTART='1'
$env:ECH_ROOM_BENCH='1'
$env:ECH_STRATEGIC_WIDTH='1920'
foreach($scene in 'dual','reconnect','recover') {
    if(Get-Process -Name rustc -ErrorAction SilentlyContinue){throw 'Build in progress'}
    $name="frames-$phase-$scene"
    $env:ECH_FRONTAGE_REVIEW=if($scene -eq 'manual'){$null}else{$scene}
    $env:ECH_TIMING_CAPTURE="$root/$name"
    $env:ECH_SAVE_DIRECTORY="$root/$name-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
    New-Item -ItemType Directory -Force -Path $env:ECH_TIMING_CAPTURE,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    & "$root/$phase.exe" --scenario=free-play *> "$root/$name.log"
    Get-Content "$root/$name.log" -Tail 5
    if($LASTEXITCODE){exit $LASTEXITCODE}
}
foreach($phase in 'before','after'){
$env:ECH_TIMING_AUTOSTART='1'
$env:ECH_ROOM_BENCH='1'
$env:ECH_STRATEGIC_WIDTH='1920'
foreach($scene in 'manual','milan','rejoin') {
    if(Get-Process -Name rustc -ErrorAction SilentlyContinue){throw 'Build in progress'}
    $name="frames-$phase-3-$scene"
    $env:ECH_FRONTAGE_REVIEW=if($scene -eq 'manual'){$null}else{$scene}
    $env:ECH_TIMING_CAPTURE="$root/$name"
    $env:ECH_SAVE_DIRECTORY="$root/$name-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
    New-Item -ItemType Directory -Force -Path $env:ECH_TIMING_CAPTURE,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    & "$root/$phase.exe" --scenario=free-play *> "$root/$name.log"
    Get-Content "$root/$name.log" -Tail 5
    if($LASTEXITCODE){exit $LASTEXITCODE}
}
}
```

## Changed files

The complete set relative to `8f086614c5d7fb2250bbaf495915d0c188cfa646` includes this report and the native evidence.

```text
crates/ech_app/src/clock/receipts.rs
crates/ech_app/src/command_cards/model.rs
crates/ech_app/src/hud/strategic/reinforcement_probe.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/operational_v3.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/opponent.rs
crates/ech_app/src/offensive.rs
crates/ech_app/src/operational_ui/dossier.rs
crates/ech_app/src/operational_ui/dossier/directives.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/operational_ui/dossier/responsibility.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/save_load.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_app/src/toolbar.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/containment.rs
crates/ech_sim/src/free_play/frontage_demo.rs
crates/ech_sim/src/free_play/frontage_demo/v3.rs
crates/ech_sim/src/frontline/topology.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/movement.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/persistence.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/army_boundary_tests.rs
crates/ech_sim/src/state/army_operations.rs
crates/ech_sim/src/state/army_operations/edit.rs
crates/ech_sim/src/state/battle_groups.rs
crates/ech_sim/src/state/command_hierarchy.rs
crates/ech_sim/src/state/containment.rs
crates/ech_sim/src/state/defensive.rs
crates/ech_sim/src/state/frontage_profile.rs
crates/ech_sim/src/state/frontage_topology.rs
crates/ech_sim/src/state/handoff/review.rs
crates/ech_sim/src/state/intelligence.rs
crates/ech_sim/src/state/intelligence/admission.rs
crates/ech_sim/src/state/intelligence/utility.rs
crates/ech_sim/src/state/offensive_execution.rs
crates/ech_sim/src/state/offensive_planner.rs
crates/ech_sim/src/state/operation_recovery.rs
crates/ech_sim/src/state/opponent.rs
crates/ech_sim/src/state/opponent/operations.rs
crates/ech_sim/src/state/opponent/organisation.rs
crates/ech_sim/src/state/opponent/validation.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/reserve_formations.rs
crates/ech_sim/src/state/unit_duty.rs
crates/ech_sim/tests/autonomous_opponent.rs
crates/ech_sim/tests/autonomous_opponent/adaptive.rs
crates/ech_sim/tests/frontage_missions.rs
crates/ech_sim/tests/offensive_recovery.rs
crates/ech_sim/tests/operational_ai_v3.rs
docs/architecture.md
docs/images/operational-ai-v3/ai-a.png
docs/images/operational-ai-v3/ai-b.png
docs/images/operational-ai-v3/live-battle.png
docs/images/operational-ai-v3/milan-recovery.png
docs/images/operational-ai-v3/milan-stalled.png
docs/images/operational-ai-v3/mission-assigned.png
docs/images/operational-ai-v3/mission-preview.png
docs/images/operational-ai-v3/mission-release.png
docs/images/operational-ai-v3/reconnection.png
docs/images/operational-ai-v3/reduction.png
docs/images/operational-ai-v3/reviews.png
docs/images/operational-ai-v3/secondary.png
docs/operational-ai-v3.md
docs/operational-ai-v3-acceptance.md
docs/operational-ai-v3-verification.md
README.md
```
