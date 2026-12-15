# Project Echelon · Operational AI V1 verification

Windows runs on 15 December 2026 used Rust and Cargo 1.98.0, the existing
lockfile, the local validated V3 package and the directories below. No map
generation, dependency changes or GIS ingestion. The loader reports 66
unresolved candidate river sides and complete mandatory Po topology.
The [player and implementation guide](autonomous-opponent-operational-ai-v1.md)
includes the shelf comparison and Milan investigation.

## Protected starting point

The checkout started clean on `Command-Interface-OOB-V3`. Local and live
origin tips matched. `main` was `c02f65a1ddff58f6ebbc49a152b9aab7f6e63a65`
and V3 was `c3b3007604acaf33f8922a8ff142c0aa2b4b6bc0`. The symmetric
difference was zero main-only and six V3-only commits. Reviewed the
[V3 acceptance record](command-interface-oob-v3-verification.md) including
1,775 standard tests, 56 opt-in cases and the native routes before the
local fast-forward. Only the development branch is published in this
delivery. Remote main stays at its prior tip.

```powershell
git status -sb
git ls-remote --heads origin
git rev-list --left-right --count main...Command-Interface-OOB-V3
git switch main
git merge --ff-only Command-Interface-OOB-V3
git switch -c Autonomous-Opponent-Operational-AI-V1
```

These are the integration steps already performed. Do not repeat them
to run the game. In the development checkout use the environment below.
Use an unused directory name for a fresh comparison. Save and preference
directories for each native case are further separated by run name.

```powershell
Set-Location E:\Project-Echelon
$root='E:/Project-Echelon/target/autonomy-v1'
$env:CARGO_TARGET_DIR="$root/build"
$env:CARGO_PROFILE_DEV_DEBUG='0'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
New-Item -ItemType Directory -Force -Path $root,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY,$env:ECH_TEST_ARTIFACT_DIRECTORY | Out-Null
cargo build --locked --offline -p ech_app
```

Offline runs require a populated Cargo cache. For a fresh installation
follow [V3 package setup](northern-italy-v3-package.md) and run
`cargo build --locked -p ech_app` with registry access first.

## Autonomous play on V3

```powershell
cargo test --release --offline --locked -p ech_sim --test autonomous_opponent -- --ignored --nocapture --test-threads=1
```

All four cases passed. The first two opposing openings give the human no
orders for 384 ticks. Each opponent found five roots, formed one Army
and two Corps, transferred one Regiment, designated a reserve and deployed
a defensive line at tick 4. At tick 20 it authored a five-cell objective
on rows −2 through 2, set Aggressive and 10% reserve, then executed at 23.
Each Army admitted 34 Battalions through its two Corps. The standing
Army master had no Battalion execution of its own.

| Observed outcome | Human A, AI B | Human B, AI A | Opposing operations, AI B |
| --- | ---: | ---: | ---: |
| Elapsed ticks | 384 | 384 | 2,880 |
| First combat tick | 96 | 105 | 65 |
| Ticks with active combat | 223 | 113 | 1,100 |
| AI attacks / advancing combatants | 13 / 21 | 5 / 11 | 1 / 2 |
| AI Battalion steps / territorial entries changing control | 369 / 25 | 292 / 13 | 164 / 6 |
| Peak occupied positions / available reserve count | 8 / 6 | 7 / 6 | 6 / 6 |
| National reviews / submitted commands | 51 / 13 | 45 / 9 | 187 / 8 |
| Movement searches / offensive paths / defensive routes | 1,557 / 1,658 / 20 | 910 / 876 / 8 | 2,199 / 2,062 / 0 |
| Tick median / p95 / maximum in ms | 1.613 / 5.501 / 18.988 | 1.291 / 3.751 / 14.636 | 0.033 / 3.005 / 22.190 |

Counts of attacks and advances come from combat records. One combat
can advance multiple Battalions. Occupied and available reserve maxima
are measured across the delegated lines and need not occur together.
The test times one uninterrupted simulation tick at a time, excluding
player admission, checkpoint work, assertions and the matching replay.
A review submitted at most one command. National work has one retained
deadline and no proposal queue. Formation intelligence backlog was zero.
Timings are local observations, with one measured run of each AI game.

* **AI B** held all five cells at q = −2 by its review at 167. It
  regrouped, observed pressure, committed the designated formation at
  199, revised the objective to q = −5 at 207 and launched at 210.
* **AI A** targeted q = 3. At 295 it committed its reserve after a
  failed contact. It held four cells at 384. The failed contact remained
  recorded, with no automatic reactivation or repeated commitment.
* **Manual sandbox** advanced 384 ticks with the original five independent
  commands per side. No opponent, plan, combat, autonomous movement or
  formation controller appeared.
* **Thirty days** used a human Country A Army with an opposing offensive
  executed after 24 ticks and repeated group advances by the independent
  Division starting at 96, four days apart. Human orders used normal
  admission. AI B held one of five cells at the end. Four contact
  failures and unavailable frontline responsibility prevented continuation.
  Neither Corps had an active execution lane. The quiet final period
  lowers the median. This was not 30 days of continuous combat.

Both sides produced 72,000 supply points from four factories in the long
run. A delivered 61,470 and ended with 42,530 national stock. B delivered
41,764 and ended with 62,236. Local consumption was 61,350 and 43,724.
Personnel losses were 4,595 and 5,283. Tests reconcile national and local
ledgers, physical identity, HQ uniqueness, control revisions against actual
entries, legal country ownership, active indexes and the command budget.

## Save and continuation evidence

Each checkpoint verifies restoration, canonical digest and byte-identical
re-encoding, followed by equal tick outcomes and state comparisons with
an uninterrupted twin. V11 requires an explicit human on the opposite
side. The loader validates the controller version, bounds, grant,
delegation, objective and pause stamp. Malformed schedules, foreign
references, overlapping authority and ambiguous actors fail validation.
The V10 manual and post-takeover paths restore without a controller.

| Checkpoint | Bytes in test envelope | BLAKE3 of canonical authority |
| --- | ---: | --- |
| B attacking, tick 96 | 163,815 | `95483a268229bfa53e11329edf495d53aba2e9f42b2733e9cfb04bc88a3736e9` |
| A attacking, tick 105 | 156,494 | `9b776191fd96b6b91a11262cf8544d279706fe993495392d8124ffb9928bd3a2` |
| Pending handoff and group loan, tick 24 | 147,115 | `f220bea67579a9d9131e38b5f4bef77cf59cc18d5c79b0cf8b873fb3a3a8da44` |
| Same duties after takeover, tick 25 | 157,060 | `f8135e59d6c07527d45211d912aca6a326115b9586e96f14afa40efe3f9dccba` |
| Opposing operations, tick 2,880 | 243,589 | `1886f803c3412432e95efb342a2ab8929815f02445b02b9c39c0628f9dbeb8c5` |

The two live battle digests also matched on native disk reload. File byte
counts include metadata and can vary with save names. The combined case
kept a human Division transfer waiting for release from relocation while
another command borrowed a Battalion for 12 ticks. The restored transfer
completed on its scheduled check and the Battalion returned to its
actual Regiment. Taking control left the pending ticket and admitted
operation intact. The new actor could not cancel the other country's ticket.

## Active fronts and scale

The paired benchmarks used the same machine and lockfile, first at V3
`c3b3007`, then at `cb7bbc5`. The only later Rust change adds a test
assertion. Each cell below is the median of three run medians and of
three run p95 values. Times are **microseconds per tick**. The paired
cases keep the national controller off to isolate changes to existing
operations. The [opposing games above](#autonomous-play-on-v3) measure
the new workload separately.

| Active scenario | Ticks measured per sample | V3 median / p95 | V1 median / p95 |
| --- | ---: | ---: | ---: |
| Free Play Army attack, manual | 384 | 55.7 / 1,628.0 | 43.5 / 1,537.6 |
| Same attack, Assisted | 384 | 79.6 / 1,597.4 | 75.9 / 1,748.8 |
| V3 encounter, uncommanded | 81 | 7.2 / 1,047.5 | 6.5 / 820.2 |
| V3 encounter, hold | 71 | 193.3 / 3,093.8 | 196.6 / 2,935.4 |
| V3 encounter, capture and hold | 384 | 11.0 / 212.6 | 10.6 / 191.4 |

The manual attack mean went from 494.92 to 471.34 µs, Assisted from
502.84 to 493.86 µs. **The Assisted p95 increased** even as the median
fell. The encounter samples measure the ongoing portion of 600 ticks.
Host scheduling varies, so small differences do not establish a speedup.

All three 600-tick authority files matched across versions, including
restart checks. Repeated work was deterministic. All 12 intelligence
cases matched their baseline authority hashes and serialized sizes.
The Army attack used 150,269 bytes and digest
`bf2c7743c6790fa04d0b3c754a8a109266f7e52be9d2766f6f8f39fcc3974946`.
Assisted used 169,038 bytes and
`eafb1eb31ed4f921167dab4917f5bd27b59dcab0d798d7849bac34089e148796`.

### Quiet hierarchies

These synthetic formations have no active front. With no controllers,
all four sizes gave a settled median / p95 of 0.3 / 0.4 µs on both
versions. The table uses **Assisted** controllers. A maximum of 16
evaluations per tick drained the initial queue within the 160-tick
startup window in all cases. The startup column counts ticks ending with
work pending. The remaining columns describe the following 384 ticks.

| Units | Controllers / initial peak | Startup ticks backlogged | Settled peak / ending backlog | Evaluations | V3 median / p95 µs | V1 median / p95 µs |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 | 100 | 6 | 6 / 0 | 753 | 2.0 / 4.1 | 2.0 / 4.0 |
| 5,000 | 500 | 31 | 22 / 0 | 3,815 | 11.9 / 19.1 | 12.0 / 19.3 |
| 10,000 | 1,000 | 62 | 22 / 2 | 4,346 | 17.1 / 20.9 | 17.9 / 24.3 |
| 20,000 | 2,000 | 124 | 16 / 0 | 4,544 | 23.7 / 30.9 | 19.9 / 25.9 |

| Units | Retained decision storage in bytes | Serialized authority in bytes |
| ---: | ---: | ---: |
| 1,000 | 82,400 | 519,362 |
| 5,000 | 412,000 | 2,562,962 |
| 10,000 | 824,000 | 5,117,463 |
| 20,000 | 1,648,000 | 10,249,463 |

Storage measures inline decisions and their vector capacities. The
serialized size covers the whole authority. Neither measures process
working set. This test exercises the existing commander scheduler.
It does not forecast the cost of 20,000 units fighting or of running
thousands of national strategies.

### Reproduction

The phase variable was `before` on the original checkout and `after`
on the candidate. Keep each result directory. Use separate Cargo target
directories when running the two source trees side by side.

```powershell
$phase='after'
foreach ($bench in 'intelligence_baseline','intelligence_benchmark','v3_playable_benchmark') {
 $argsBench = @("$root/$bench-$phase.json")
 if ($bench -eq 'v3_playable_benchmark') { $argsBench=@('--ticks=600','--repeats=3',"--output=$root/active-$phase") }
 cargo run --release --locked --offline -p ech_sim --example $bench -- @argsBench *> "$root/$bench-$phase.log"
 Get-Content "$root/$bench-$phase.log" -Tail 4
 if ($LASTEXITCODE -ne 0) {exit $LASTEXITCODE}
}
Get-ChildItem "$root/active-before/*-authority-digests.json" | ForEach-Object {
    $other = Join-Path "$root/active-after" $_.Name
    if ((Get-FileHash $_.FullName).Hash -ne (Get-FileHash $other).Hash) { throw $_.Name }
}
```

## Native play and evidence

Instrumented Bevy windows ran real Free Play, including UI interactions,
map strokes, fixed ticks, saves and reloads. The probes use framework
pointer events and selection adapters. No physical mouse playtest or
independent assessment of difficulty was performed. The checked-in PNGs
are lossless conversions of the native captures. The guide compares
[shelf layouts](autonomous-opponent-operational-ai-v1.md#commander-shelf-v31)
and links the [four Milan views](autonomous-opponent-operational-ai-v1.md#why-the-army-stopped-short-of-milan).

| View | Observation |
| --- | --- |
| [Setup](images/autonomous-opponent-operational-ai-v1/free-play-menu.png) | Start as B against A, paused at tick zero. |
| [Commands](images/autonomous-opponent-operational-ai-v1/ai-commands.png) | AI B has an Army, two Corps and a designated reserve at 3. |
| [Defence](images/autonomous-opponent-operational-ai-v1/ai-defence.png) | Both delegated lines have defensive duties at 18. |
| [Offensive](images/autonomous-opponent-operational-ai-v1/ai-offensive.png) | Two live Corps lanes and admitted participants at 35. |
| [Battle](images/autonomous-opponent-operational-ai-v1/ai-battle.png) | First AI B contact, tick 96. |
| [Reload](images/autonomous-opponent-operational-ai-v1/ai-reloaded.png) | AI A battle restored from disk, tick 105. |
| [Regroup](images/autonomous-opponent-operational-ai-v1/ai-regroup.png) | AI B enters its post-completion recovery break at 167. |
| [Renewed attack](images/autonomous-opponent-operational-ai-v1/ai-renewed.png) | The revised plan is executing at 211. |
| [Reinforcement](images/autonomous-opponent-operational-ai-v1/ai-commitment.png) | AI A commits after a failed attack at 295. |
| [Failed contact](images/autonomous-opponent-operational-ai-v1/ai-failed-contact.png) | Failure retained at 303. |
| [Takeover](images/autonomous-opponent-operational-ai-v1/ai-takeover.png) | Explicit control transfer on the paused clock. |

The regroup image shows a real post-success wait. Recovery from low
stock was checked separately under controlled conditions. The menu
probe originally expected obsolete scope text. It was updated to
exercise the visible opponent choice and confirm the restored side.
The assignment route covered right-click, Escape, a missed drop, tray
and OOB drops, Shift+Enter, stale review, Corps transfer, detachment
and rejoin. A separate Army transfer moved the two rosters from 25/9
to 16/18. The pending, delegation, manual A and Corps-first B routes
passed. A's manual reload matched the V3 baseline digest
`5643b3c035c9b195e0a638feea5a2efa6e4fb383cb4eeb2eea997c1fc7ad8871`.

### Native responsiveness

One 1920 × 1080 debug run per version captured 240 consecutive frames
in four 60-frame segments. These are median / p95 inter-frame times
in milliseconds in the manual sandbox.

| Activity | V3 | V1 |
| --- | ---: | ---: |
| Paused | 44.593 / 50.453 | 43.339 / 46.207 |
| Camera | 46.235 / 50.480 | 45.892 / 48.069 |
| Browser | 43.945 / 57.232 | 43.383 / 56.711 |
| Running at speed 4 | 48.202 / 50.592 | 47.811 / 50.677 |

The clock advanced 93 and 92 ticks. During the separate AI probes,
stepping frames ran up to two simulation ticks. The probe excluded
capture waits, disk reload and takeover. Times are in milliseconds.

| Opponent | Samples | PreUpdate interval median / p95 / max | Simulation median / p95 |
| --- | ---: | ---: | ---: |
| A | 153 | 86.375 / 143.836 / 257.944 | 30.104 / 78.612 |
| B | 108 | 86.537 / 158.746 / 307.826 | 26.271 / 96.407 |

The active debug sessions showed uneven frame delivery. They include
different battle workloads and clock stepping from the quiet manual
comparison. These observations give no release frame-rate guarantee.

### Native commands

Run each case in a fresh PowerShell session with the isolated environment
above. The following function groups the capture setup and flags used
in the runs. Use the V3 executable for the three before cases. It was
retained locally as `$root/build/debug/v3-baseline.exe` before editing.
All other cases use the development executable.

```powershell
function Invoke-EchelonCapture([string]$name) {
    $env:ECH_SAVE_DIRECTORY="$root/$name-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$root/$name-prefs"
    $env:ECH_STRATEGIC_WIDTH='1920'
    New-Item -ItemType Directory -Force -Path "$root/$name",$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $exe="$env:CARGO_TARGET_DIR/debug/ech_app.exe"
    if ($name -like '*-before') { $exe="$env:CARGO_TARGET_DIR/debug/v3-baseline.exe" }
    $launch=@('--scenario=free-play')
    if ($name -eq 'menu-final') {
        $env:ECH_SCENARIO_PROBE='1'
        $env:ECH_SCENARIO_CAPTURE_DIRECTORY="$root/$name"
        $env:ECH_FREE_PLAY_OPPONENT='1'
        $launch=@()
    } elseif ($name -like 'frames-*') {
        $env:ECH_TIMING_CAPTURE="$root/$name"
        $env:ECH_TIMING_AUTOSTART='1'
        $env:ECH_ROOM_BENCH='1'
    } elseif ($name -in 'shelf-before','shelf-after','final-shelf','shelf-compact','shelf-assignment','final-assignment') {
        $env:ECH_INTERFACE_CAPTURE="$root/$name"
        if ($name -in 'shelf-after','final-shelf') { $env:ECH_SHELF_ROUTE='1' }
        if ($name -eq 'shelf-compact') {
            $env:ECH_STRATEGIC_WIDTH='1280'
            $env:ECH_REINFORCEMENT_SCALE='2'
        }
        if ($name -like '*-assignment') { $env:ECH_ASSIGNMENT_ROUTE='1' }
        if ($name -eq 'shelf-assignment') { $env:ECH_SECOND_ARMY_ROUTE='1' }
    } else {
        $env:ECH_REINFORCEMENT_CAPTURE="$root/$name"
        if ($name -in 'opponent-a','opponent-b') {
            $env:ECH_OPPONENT_ROUTE='1'
            $env:ECH_FREE_PLAY_OPPONENT='1'
            $env:ECH_OPPONENT_RELOAD='1'
            $env:ECH_FREE_PLAY_SIDE=if ($name -eq 'opponent-a') { 'B' } else { 'A' }
            $env:ECH_REINFORCEMENT_COUNTRY=$env:ECH_FREE_PLAY_SIDE
        }
        if ($name -eq 'milan-final') { $env:ECH_MILAN_ROUTE='1' }
        if ($name -eq 'final-pending') {
            $env:ECH_HANDOFF_ROUTE='1'
            $env:ECH_HANDOFF_PENDING='1'
        }
        if ($name -eq 'final-delegation') {
            $env:ECH_INTELLIGENCE_ROUTE='1'
            $env:ECH_COMMANDER_DEMO='1'
        }
        if ($name -eq 'final-legacy') {
            $env:ECH_REINFORCEMENT_COUNTRY='B'
            $env:ECH_REINFORCEMENT_CORPS_FIRST='1'
        }
    }
    & $exe @launch *> "$root/$name.log"
    if ($LASTEXITCODE -ne 0) { throw "See $root/$name.log" }
}
Invoke-EchelonCapture 'opponent-b'
```

To repeat a different case, replace the last line above with one command
from the table in a fresh session. This keeps environment flags separate.

| Native probe | Command |
| --- | --- |
| Country B against A | `Invoke-EchelonCapture 'opponent-a'` |
| Scenario browser | `Invoke-EchelonCapture 'menu-final'` |
| Original shelf | `Invoke-EchelonCapture 'shelf-before'` |
| Expanded shelf | `Invoke-EchelonCapture 'shelf-after'` |
| Compact reports | `Invoke-EchelonCapture 'shelf-compact'` |
| Army transfer | `Invoke-EchelonCapture 'shelf-assignment'` |
| Original manual A | `Invoke-EchelonCapture 'army-before'` |
| Original frames | `Invoke-EchelonCapture 'frames-before'` |
| Candidate frames | `Invoke-EchelonCapture 'frames-after'` |
| Milan | `Invoke-EchelonCapture 'milan-final'` |
| Shelf regression | `Invoke-EchelonCapture 'final-shelf'` |
| Assignment regression | `Invoke-EchelonCapture 'final-assignment'` |
| Pending handoff | `Invoke-EchelonCapture 'final-pending'` |
| Commander permissions | `Invoke-EchelonCapture 'final-delegation'` |
| Manual B, Corps first | `Invoke-EchelonCapture 'final-legacy'` |
| Manual A | `Invoke-EchelonCapture 'final-manual'` |

## Acceptance and regressions

| Goal | Checked outcome |
| --- | --- |
| A–C | Both human sides faced an autonomous opponent on the validated V3 map. The manual sandbox stayed idle. The browser and both disk reloads passed. |
| D | The native shelf retained the same Army on both Corps, then collapsed explicitly. Tests cover expansion independent of selection, child pages, compact parent access and invalidation. |
| E–G | Milan passed headless and native. Both Corps executed, moved, fought and captured ground. At 102 the split left two blocked scopes. At 384 the Army was still short of its objective. |
| H–J | The opponent deployed, retained reserves, attacked, regrouped and issued a revised plan after success. The opposite opening retained a failed contact and used a single reinforcement. A controlled recovery test required stock, readiness, elapsed dwell and unchanged pause revisions. |
| K–M | Manual orders, stale proposals, human pauses, failed latches, rejected actors, delegation and membership were exercised. The live transfer, temporary loan and takeover covered real operational parents and a pending release across load. |
| N–O | Day 30 reconciled membership, headquarters, territory, supply production, consumption, personnel losses and replay. No artificial captures or changes to odds. |
| P–R | The paired active, synthetic and native measurements are above. Formatting, workspace check, strict Clippy, standard tests, opt-in cases, map, Po crossing, older saves and fresh-process continuation passed. |

### Milan and focused checks

To reproduce the Milan run use the last command in the opt-in block
below. The earlier baseline test used an archive of V3 and the first
version of the same command fixture, before adding the progress API
assertions and factory experiment. The archived game code was unmodified.
Its final 384-tick counters match the current run. The native route
stops after showing the split. The headless run then sets the player's
factory allocation to zero, observes 0/3,000 participant stock at tick
2,592 and restores four factories. Stock returns to 3,000/3,000 by
tick 3,456. This does not restore missing Corps authority.

```powershell
$pre="$root/reproduction"
$env:CARGO_TARGET_DIR="$root/baseline-build"
cargo test --manifest-path "$pre/Cargo.toml" --locked --offline -p ech_sim --test command_reinforcement free_play_milan_progress -- --ignored --nocapture
$env:CARGO_TARGET_DIR="$root/build"
```

The archived copy is a local test artefact. The following focused runs
used the development checkout at their respective milestones. Counts
overlap later suites.

```powershell
cargo test --offline --locked -p ech_app -- command_cards command_tray hud_tests shelf_double_locate
cargo test --offline --locked -p ech_sim --lib progress_ -- --nocapture
cargo test --offline --locked -p ech_app -- --include-ignored --test-threads=1 operational_room offensive operational_ui::dossier player_inspector
cargo test --locked --offline -p ech_sim --lib -- command_v13_ reserve_ defensive_ ready_rear failed_contact
cargo test -p ech_sim --lib defensive -- continuity fallback --include-ignored
cargo test --offline --locked -p ech_sim --test command_intelligence intelligence_manual_matches_pre_feature_digest_and_legacy_envelope -- --ignored --nocapture
cargo test --offline --locked -p ech_sim --lib -- opponent_ command_authority intelligence_
cargo test --locked --offline -p ech_app -- --include-ignored --test-threads=1 --skip free_play_opponent_restores opponent_ scenario_browser personnel_ui hud_tests
cargo test --offline --locked -p ech_app -- --include-ignored --test-threads=1 free_play_opponent opponent_brief sandbox_control_switch
cargo test --offline --locked -p ech_sim --lib -- opponent_ persistence:: free_play::
cargo test --locked --offline -p ech_sim --lib -- v2_posture_cannot_legalise progress_
```

In order these passed 17, 8, 38, 110, 67, 1, 25, 41, 4, 28 and 9 tests.
The fourth run skipped two opt-in cases and the tenth skipped one.
The manual compatibility check exercises 1,200 ticks. The last run
distinguishes an impassable lane after 100 ticks on each posture from
temporary stack congestion. Reading the report leaves the search count
unchanged.

Early failures included an active child under a Planned parent, a shared
defending stack that could lose both guards and an initial organisation
pass that missed roots without an existing superior. The focused tests
and both openings passed after the fixes. The handoff fixture initially
assumed a direct return to a Brigade. Its assertion now checks the
actual intervening Regiment. Stock and readiness threshold tests use
controlled unit-test inputs after normal launch. The V3 campaigns use
ordinary commands and unmodified combat and production outcomes.

### Complete verification

Run after the environment setup. The final formatting pass also checked
all 38 distinct files found through Rust `include!` directives.

```powershell
cargo fmt --all
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
$files | Set-Content "$root/included.txt"
Write-Output $files.Count
rustfmt --edition 2024 --check $files
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
```

| Command | Result |
| --- | --- |
| Format, included sources, check and Clippy | Passed, warnings denied under Clippy |
| Workspace all targets | 1,792 passed, 74 ignored by default, zero failures |
| Macro and overview filters | 32 and 22 passed |
| Mapgen with no arguments | Exited successfully, printed contracts, wrote no assets |

```powershell
cargo test --locked --offline -p ech_app -- --ignored --test-threads=1 --nocapture --skip fresh_process_worker --skip measure_save_load_idle_and_tick_adapter_overhead
cargo test --locked --offline -p ech_sim --lib -- --ignored --test-threads=1 --nocapture --skip process_worker
cargo test --locked --offline -p ech_sim --tests -- --ignored --test-threads=1 free_play_v3_army_edit free_play_v3_reinforcement free_play_v3_handoff sustainability_live_army intelligence_ legacy_v8_handoff hierarchy_v3_rivers battle_groups_v3
cargo test --locked --offline -p ech_sim --tests -- --ignored --test-threads=1 battle_groups_exit_two_fresh_process_loads_continue_through_return_exactly external_v3_disk_process_frontline_continuation logistics_v3_ logistics_mid_recovery v3_playable_ existing_v3_po v3_canonical_crossing v3_native_river v3_po_attack --skip process_worker
cargo test --locked --offline -p ech_app measure_save_load_idle_and_tick_adapter_overhead -- --ignored --test-threads=1 --nocapture
cargo test --locked --offline -p ech_sim --test command_reinforcement free_play_milan_progress -- --ignored --nocapture
```

These runs passed 24, 5, 14, 15, 1 and 1 tests respectively. With the
four release tests above, **64 additional cases** passed. The remaining
ten ignored entries are subprocess workers used by their parent tests.
The opt-in cases include older supply rules, V8 and V9 compatibility,
crossing saves, river penalties, mandatory Po edges, active hierarchy
saves, battle group return, logistics recovery and the legacy opponent.
The test and timing artefacts stay under the isolated target directory.

## Changed files

All 82 paths relative to the integrated V3 baseline. The list includes the
19 native images and this report. The feature branch retains the original
six V3 commits in its ancestry.

```text
AGENTS.md
README.md
crates/ech_app/src/command_cards.rs
crates/ech_app/src/command_cards/model.rs
crates/ech_app/src/command_cards/tests.rs
crates/ech_app/src/command_tray.rs
crates/ech_app/src/diagnostics.rs
crates/ech_app/src/hud.rs
crates/ech_app/src/hud/opponent.rs
crates/ech_app/src/hud/strategic/interface_probe.rs
crates/ech_app/src/hud/strategic/reinforcement_case.rs
crates/ech_app/src/hud/strategic/reinforcement_probe.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/milan.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/opponent.rs
crates/ech_app/src/offensive.rs
crates/ech_app/src/operational_ui.rs
crates/ech_app/src/operational_ui/dossier/model.rs
crates/ech_app/src/operational_ui/dossier/tests.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/country.rs
crates/ech_app/src/save_load.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_app/src/toolbar.rs
crates/ech_app/src/toolbar/room.rs
crates/ech_app/src/toolbar/room_tests.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/persistence.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/command_v13_tests.rs
crates/ech_sim/src/state/defensive.rs
crates/ech_sim/src/state/defensive_tests.rs
crates/ech_sim/src/state/intelligence/observation/operations.rs
crates/ech_sim/src/state/offensive_execution.rs
crates/ech_sim/src/state/offensive_planner.rs
crates/ech_sim/src/state/offensive_planner_tests.rs
crates/ech_sim/src/state/offensive_reserve_tests.rs
crates/ech_sim/src/state/opponent.rs
crates/ech_sim/src/state/opponent/observation.rs
crates/ech_sim/src/state/opponent/observation/tests.rs
crates/ech_sim/src/state/opponent/operations.rs
crates/ech_sim/src/state/opponent/organisation.rs
crates/ech_sim/src/state/opponent/tests.rs
crates/ech_sim/src/state/opponent/validation.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/progress.rs
crates/ech_sim/src/state/progress/history.rs
crates/ech_sim/src/state/progress/observation.rs
crates/ech_sim/src/state/progress/tests.rs
crates/ech_sim/src/state/reserve_formations.rs
crates/ech_sim/tests/autonomous_opponent.rs
crates/ech_sim/tests/autonomous_opponent/continuation.rs
crates/ech_sim/tests/autonomous_opponent/evidence.rs
crates/ech_sim/tests/autonomous_opponent/handoff.rs
crates/ech_sim/tests/command_reinforcement.rs
docs/architecture.md
docs/autonomous-opponent-operational-ai-v1-verification.md
docs/autonomous-opponent-operational-ai-v1.md
docs/command-interface-oob-v3.md
docs/images/autonomous-opponent-operational-ai-v1/ai-battle.png
docs/images/autonomous-opponent-operational-ai-v1/ai-commands.png
docs/images/autonomous-opponent-operational-ai-v1/ai-commitment.png
docs/images/autonomous-opponent-operational-ai-v1/ai-defence.png
docs/images/autonomous-opponent-operational-ai-v1/ai-failed-contact.png
docs/images/autonomous-opponent-operational-ai-v1/ai-offensive.png
docs/images/autonomous-opponent-operational-ai-v1/ai-regroup.png
docs/images/autonomous-opponent-operational-ai-v1/ai-reloaded.png
docs/images/autonomous-opponent-operational-ai-v1/ai-renewed.png
docs/images/autonomous-opponent-operational-ai-v1/ai-takeover.png
docs/images/autonomous-opponent-operational-ai-v1/free-play-menu.png
docs/images/autonomous-opponent-operational-ai-v1/milan-approach.png
docs/images/autonomous-opponent-operational-ai-v1/milan-battle.png
docs/images/autonomous-opponent-operational-ai-v1/milan-planned.png
docs/images/autonomous-opponent-operational-ai-v1/milan-split.png
docs/images/autonomous-opponent-operational-ai-v1/shelf-before.png
docs/images/autonomous-opponent-operational-ai-v1/shelf-compact.png
docs/images/autonomous-opponent-operational-ai-v1/shelf-first.png
docs/images/autonomous-opponent-operational-ai-v1/shelf-second.png
docs/northern-italy-free-play.md
```
