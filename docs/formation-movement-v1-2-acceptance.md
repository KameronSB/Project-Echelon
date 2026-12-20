# Project Echelon · Formation Movement V1.2 acceptance

[Controls and paused reviews](formation-movement-v1-2.md) · [Release measurements](formation-movement-v1-2-performance.md) · [Previous controls and native images](formation-movement-v1-1-acceptance.md)

The development branch is `Formation-Movement-V1.2`. The clean starting checkout and remote main both pointed to `c9aca6f30c68b2dcbded3162e06fcea058355a09`. Four GPT-6.2 Sol specialists ran at high effort without a model fallback. Initial read-only audits covered authority, deployment, Bevy input and independent verification. They worked in separate detached worktrees after agreeing the simulation and review interfaces. The lead integrated and tested the combined changes. A second authority review identified the Corps scope problem below.

## What changed in play

| Starting condition | Observation and check |
| --- | --- |
| Click a physical command post | The first click selects just the physical HQ. The second selects the effective formation. Neither changes the simulation or queues a command. The [previous direct order](images/formation-movement-v1-1/direct.png) used left-click. [The new order](images/formation-movement-v1-2/direct.png) uses right-click. Left-click remains available to change selection. |
| Eight assigned Battalions in a nine-Battalion Division | The synthetic 15-edge fixture first calls the legacy preview and asserts eight exclusions. On the same state, player review reports eight releases and all ten physical participants. Forging the release list rejects the whole request. [V3 review](images/formation-movement-v1-2/release.png) and [after acceptance](images/formation-movement-v1-2/ordered.png) show the playable case. |
| Routine duty on the installed V3 map | An independent fixture on each side finds four routine exclusions through the old API. The reviewed order moves all ten, keeps the authored geometry and administrative roster, stays in place for 32 ticks after arrival and accepts a repeat. Restored continuations and country, forgery and stale-order checks pass. |
| Protected or busy members | [A-01 keeps its direct order](images/formation-movement-v1-2/protected.png). A majority immobilised by protected work or engagement blocks admission. Active combat, another command’s containment responsibility, unresolved withdrawal and inadequate inherited coverage cannot be bypassed. The tests also exercise whole reserve release, an owner pausing ordinary offensive work, existing counterattacks, replacement coverage and command handoffs. |
| Add a command to a front | [Ctrl-right on a visible Corps sector](images/formation-movement-v1-2/combined.png) presents organisation and participation together. [V reviews withdrawal](images/formation-movement-v1-2/leave.png) and retains the superior after approval. [Country B controls](images/formation-movement-v1-2/actions.png) show both actions and [U returns to independence](images/formation-movement-v1-2/independent.png). The pending transfer route reloads and cancels without losing the march. |
| Split, attach or expire | The accepted roster stays fixed. A participant that leaves authority loses only its own lease. Reparenting inside a retained root leaves the march intact. New attachments wait for a new order. An existing battle group fixture creates a timed loan, saves, crosses expiry and checks that the host continues without the returned members. |
| Large or HQ-less command | Both-faction fixtures cover Regiment, Brigade, Division, Corps, Army and an existing Army Group. The [organic Regiment](images/formation-movement-v1-2/organic.png) moves three members without its parent’s HQ. The [new Army](images/formation-movement-v1-2/army.png) retains two real Corps. A zero-staff active command post can travel. An exhausted Battalion cannot acquire that exception. |
| Secure or threatened destination | Tests check the secure lead HQ slot, friendly paths, connected group areas, rearward threatened HQs, repeat-direction stability and automatic travel facing. Blocked terrain, full cells, shared bottlenecks, a partially assembled plan, cancellation and a rejected replacement exercise the normal capacity and travel checks. The 480-member test allocates 480 different destinations. |
| Select at different scales | [Three HQ identities at Macro](images/formation-movement-v1-2/selection.png) survive zoom, stack selection and resize. Unit and effective ancestor selection determine route visibility. Tests cover hidden unselected movement, representative descendant paths, waypoint continuity and cache invalidation. [Compact optional planning](images/formation-movement-v1-2/compact.png), [arrival](images/formation-movement-v1-2/held.png) and [queued stop](images/formation-movement-v1-2/queue.png) show the smaller window. |
| Right-click an enemy | [An occupied point](images/formation-movement-v1-2/advance.png) creates a local capture-and-hold task. A free Division uses one click. Existing work can require a review. An organic Regiment uses the normal tactical advance executor. A higher formation keeps execution with a real Corps. |

## Findings from actual play

I used a temporary Rust command console for unscripted decisions on the checked-in Free Play map. It called the public country-command interface and inspected units, movement and objectives between decisions. I replayed the preceding input sequence to reach each decision point. I checked movement and combat indexes during the run.

* I sent A’s Brigade 115 to (-2, 6) and B’s Division 240 to (3, -6). At tick 32 I appended (-4, 8) for A and redirected B to (5, -8). At 132, B had arrived. A deep order for B at (-19, 24) was refused and its existing order survived. I sent A’s organic Regiment 111 to (-3, 7). At 204, A’s Brigade held its queued destination. At 340 I sent Division 130 to the occupied (1, 2). At 420 it was approaching. At 580 its objective was secured.
* In a separate run Division 130 assembled at (-5, 1) by tick 155. Transferring directly to (1, 2) originally left all nine Battalions at assembly with `DonorWouldOpenGap` at ticks 315 and 755. The fix releases the reviewed march on the unpublished candidate before allocating the sector. It carries legal approach routes into the existing offensive safety holds. The replay reached combat by tick 315 and secured the objective by 755. The regression restores immediately after the transition and compares 600 ticks.
* The same ordering resolves a higher-command conflict. An Army’s complete march includes HQs and other Corps outside the execution sector. Only the selected root may release its own whole march. A child cannot cancel an unrelated superior lease. The test checks the owner, execution Corps, travel, retained state and restored continuation. In the two-Corps Army review I sent all 32 members to (-5, 6). At tick 320 I reviewed the end of that march for an advance on (1, 2). Its execution sector had 12 Battalions. The objective was secured at tick 520.
* Small organic groups could all stop short of the point because the normal area allocator favoured nearer cells. A tactical point now reserves the target for the quickest eligible member, breaking ties by stable ID. The other members use ordinary area allocation. A fresh test of Regiment 111 sent three Battalions towards (1, 2) and reached actual combat by tick 160. Its superior retained command.
* The initial advance fixture also exposed a stall without a prior march. Offensive activation cleared the approach before soldiers reached the line. Preserving the validated approach now allows ordinary contact. The independent V3 test restores on admission, at tick 48 and at first combat, checks exact progression for 600 ticks, and observes a secured objective under Side A control.

## Interaction evidence and limits

The Windows renderer ran the production Bevy window, camera, picking, UI, selection, queue and receipt systems. The probes inject framework input and may set up a position or focus the camera. They exercise actual screen-space targets, including the Confirm button and a frontline edge. The PNGs preserve the original framebuffer dimensions. The desktop automation bridge could not open its native pipe and exposed no desktop surfaces. Physical mouse use and subjective human playability remain unverified. The separate unscripted console session exercised simulation decisions.

The wider layout used 1920 × 1080 at 1.0 and the compact layout used 1280 × 720 at 1.25. The overlap route verified 25 checkpoints. Both countries ran rapid assignment and pending handoff. Tests covered Auto, Macro, Formations and tactical views. The review browser preserved the existing `march-army` reporting example after a duplicate key was caught during testing. Use `march-army-move` to march the Army. An early legacy double-click probe needed an isolated rerun under load. The complete later native run passed.

A player march is bounded at 512 physical participants and 128 groups per root. A batch has at most 16 independent roots. Assembly searches up to radius 40 and 4,096 cells. Close threats are observed within three cells. A new point advance considers up to 61 cells and builds at most 13 valid connected edges. Separate pockets and pending missions keep their own authority. A coordinated objective requires an eligible single primary sector. Individual engagement, protected destinations and a queue through a live operational lease can still require a different order. New Army Group creation, personnel modifiers and new transport systems are outside this change.

## Results

| Verification | Observed result |
| --- | --- |
| Formatting, workspace check and strict Clippy | Passed. Checked 39 directly included Rust files as well. |
| Default workspace tests | 1,867 passed, 115 marked ignored, zero failures across 43 test binaries. |
| Targeted filters | 17 simulation tests, 105 app tests, 32 macro tests and 22 overview tests passed. The standard suite includes these tests. |
| Explicit opt-ins | 101 distinct tests passed. The runs included 80 primary filtered workspace cases, the 30-day roster, five app measurements, 13 release integration tests, five release frontage profiles and three V1.2 tests. Six cases overlap across runs. These counts exclude worker results. |
| Installed Free Play | All three public-command integration tests passed in debug and release, including the assembled Division handoff. The release run matched the three recorded final authority digests. |
| Native app | Debug build and Cargo launch passed. All 22 initial and 15 follow-up routes passed, with 26 distinct cases across the two runs. See the performance report for the release window measurements. |
| Map checks | Help, validation and grid contract passed. Read 2,230 cells, 16 parents and 247 canonical river edges. The existing warning for 66 unresolved candidate sides remains. Required Po topology is complete. No map assets changed. |

The 115 opt-in entries include 13 worker entry points and one historical reference generator. I ran the parent tests and preserved the installed reference files. Early builds exposed a system parameter limit, a wrong unit-role name and the review alias collision. A native test exposed a shortcut blocked by its own panel and the Army fixture exposed active HQs awaiting staff. All were corrected before the final checks. Windows prevented replacing an executable in use by a pre-existing session. I left that session running and built the release with a separate target directory. It emitted 31 unused import and dead code warnings in the release configuration without the debug probes, as in the previous version. The required all-feature development Clippy command completed without warnings.

## Verification commands

The commands below use the same Cargo options and test filters as the recorded runs. Output redirection, per-run filenames and ordering of independent checks are normalised. The profiler commands and release frame settings are in the [performance report](formation-movement-v1-2-performance.md). Builds, preferences, temporary save files and timing output used C drive temporary storage. The original map, V1 opponent save and V3.1 references remained in place.

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
$root="$env:TEMP/ech-fm12-c9aca6f"
$env:CARGO_TARGET_DIR="$env:TEMP/Project-Echelon-build/4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'E:/Project-Echelon/target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName
$env:ECH_V31_LEGACY_CHECKPOINTS='E:/Project-Echelon/target/ai31/perf/checkpoints'
cargo fmt --all
cargo fmt --all -- --check
"format $LASTEXITCODE"
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"include count $($files.Count)"
rustfmt --edition 2024 --check $files
"includes $LASTEXITCODE"
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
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
git -c core.safecrlf=false diff --check c9aca6f
$dir="$root/cargo-capture"
$env:ECH_SAVE_DIRECTORY="$dir-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
$env:ECH_STRATEGIC_WIDTH='1920'
$env:ECH_FRONTAGE_REVIEW='march-release'
$env:ECH_MARCH_REVIEW_CAPTURE=$dir
cargo run -p ech_app -- --scenario=free-play --faction=A
$env:CARGO_TARGET_DIR="$root/release-target"
cargo build --offline --locked --release -p ech_app
```

### Native pointer and review commands

Launch each probe in a new directory to isolate saves, preferences and screenshots. These commands combine two passing runs into one list of distinct cases. The earlier run included browser, stack, legacy, both countries’ rapid and handoff routes and direct moves in each zoom mode. The subsequent run exercised the new hostile click, rechecked all four new reviews and the repeat, queue, partial, load and two-command examples. The probes check the command results separately from saving the frames.

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
$root="$env:TEMP/ech-fm12-c9aca6f"
$env:CARGO_TARGET_DIR="$env:TEMP/Project-Echelon-build/4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'E:/Project-Echelon/target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName
$env:ECH_V31_LEGACY_CHECKPOINTS='E:/Project-Echelon/target/ai31/perf/checkpoints'
Copy-Item "$env:CARGO_TARGET_DIR/debug/ech_app.exe" "$root/debug-app.exe" -ErrorAction Stop
$failed=0
foreach ($case in 'direct-march-join','direct-march-army-move','direct-march-advance','direct-march-release','pointer','direct-march-regiment','direct-march-organic','direct-march-brigade','direct-march-direct','browser','stack','rapidA','rapidB','handoffA','handoffB','legacy','march-full','march-duty','march-release','march-join','march-army-move','march-advance','hostile-click','march-partial','march-load','march-two') {
$dir="$root/capture-$case"
$env:ECH_SAVE_DIRECTORY="$dir-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
foreach ($variable in 'ECH_FORMATION_MARCH_CAPTURE','ECH_REVIEW_BROWSER_CAPTURE','ECH_FRONTAGE_REVIEW','ECH_MARCH_REVIEW_CAPTURE','ECH_RELOCATION_CAPTURE','ECH_REINFORCEMENT_CAPTURE','ECH_RAPID_ROUTE','ECH_HANDOFF_ROUTE','ECH_HANDOFF_PENDING','ECH_REINFORCEMENT_SCALE','ECH_REINFORCEMENT_COUNTRY','ECH_REINFORCEMENT_CORPS_FIRST','ECH_COMMAND_INPUT_CAPTURE','ECH_COMMAND_INPUT_FIXTURE') {
[Environment]::SetEnvironmentVariable($variable,$null,'Process')
}
[Environment]::SetEnvironmentVariable("ECH_ADVANCE_ROUTE",$null,"Process")
$env:ECH_STRATEGIC_WIDTH='1920'
$arguments=@('--scenario=free-play','--faction=A')
if ($case -like 'rapid*' -or $case -like 'handoff*') {
$env:ECH_REINFORCEMENT_CAPTURE=$dir
if ($case -like 'rapid*') { $env:ECH_RAPID_ROUTE='1' } else { $env:ECH_HANDOFF_ROUTE='1'; $env:ECH_HANDOFF_PENDING='1' }
if ($case -like '*B') { $env:ECH_REINFORCEMENT_COUNTRY='B';$env:ECH_STRATEGIC_WIDTH='1280';$env:ECH_REINFORCEMENT_SCALE='1.25' }
} elseif ($case -eq 'hostile-click') { $env:ECH_ADVANCE_ROUTE='1';$env:ECH_FRONTAGE_REVIEW='march-direct';$env:ECH_FORMATION_MARCH_CAPTURE=$dir }
elseif ($case -eq 'pointer') { $env:ECH_FORMATION_MARCH_CAPTURE=$dir }
elseif ($case -like 'direct-*') { $env:ECH_FRONTAGE_REVIEW=$case.Substring(7); $env:ECH_FORMATION_MARCH_CAPTURE=$dir }
elseif ($case -eq 'browser') { $env:ECH_REVIEW_BROWSER_CAPTURE=$dir; $arguments=@() }
elseif ($case -eq 'legacy') { $env:ECH_RELOCATION_CAPTURE=$dir }
elseif ($case -eq 'stack') { $env:ECH_COMMAND_INPUT_CAPTURE=$dir;$env:ECH_COMMAND_INPUT_FIXTURE='stack';$arguments=@('--scenario=italy') }
else { $env:ECH_FRONTAGE_REVIEW=$case; $env:ECH_MARCH_REVIEW_CAPTURE=$dir }
& "$root/debug-app.exe" @arguments *> "$dir.log"
"Run $case exited $LASTEXITCODE"
if ($LASTEXITCODE) {$failed++; Get-Content "$dir.log" -Tail 10} else { Get-Content "$dir.log" -Tail 2 }
}
exit $failed
```

### Interactive command checks

The temporary console used the same V3 setup as `crates/ech_sim/tests/formation_movement_v12.rs`. A token gives the side, formation and axial point. A plus queues. A tick token advances the clock. I chose the next tokens after reading the previous result. The final sequences are recorded here to make the decisions reproducible through the public APIs. The scratch executables are local test aids. The committed regression tests use the ordinary Cargo test runner.

```powershell
rustc --edition 2024 --crate-name player_session -L "dependency=$deps" --extern "ech_core=$core" --extern "ech_sim=$sim" "$root/try.rs" -o "$root/play.exe"
& "$root/play.exe" 'a,115,-2,6' 'b,240,3,-6' 'tick,32' 'a+,115,-4,8' 'b,240,5,-8' 'tick,100' 'b,240,-19,24' 'a,111,-3,7' 'tick,72' 'tick,136' 'a,130,1,2' 'tick,80' 'tick,160'
& "$root/play6.exe" 'a,111,1,2' 'tick,160'
& "$root/play6.exe" 'a+,110,1,2' 'tick,160'
& "$root/play5.exe" 'a,130,-5,1' 'tick,155' 'a,130,1,2' 'tick,600'
& "$root/army6.exe" 'a,1,-5,6' 'tick,320' 'a,1,1,2' 'tick,200'
```

## Changed files

All 77 paths are relative to the repository root. The list includes the 15 native PNGs and both machine-readable comparisons.

```text
README.md
crates/ech_app/src/battle_groups_probe.rs
crates/ech_app/src/clock.rs
crates/ech_app/src/clock/receipts.rs
crates/ech_app/src/formation_overview_ui.rs
crates/ech_app/src/frontline.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/handoff.rs
crates/ech_app/src/macro_overview_ui.rs
crates/ech_app/src/movement.rs
crates/ech_app/src/personnel_ui/handoff.rs
crates/ech_app/src/personnel_ui/handoff/briefing.rs
crates/ech_app/src/personnel_ui/manager.rs
crates/ech_app/src/personnel_ui/rapid.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/relocation/march.rs
crates/ech_app/src/relocation_probe.rs
crates/ech_app/src/relocation_probe/march.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/selection.rs
crates/ech_app/src/session.rs
crates/ech_app/src/simulation.rs
crates/ech_app/src/toolbar.rs
crates/ech_app/src/ui_theme.rs
crates/ech_app/src/units/micro_stacks.rs
crates/ech_sim/examples/formation_movement_benchmark.rs
crates/ech_sim/examples/support/formation_movement_routing.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/contact.rs
crates/ech_sim/src/free_play/march_review.rs
crates/ech_sim/src/frontline.rs
crates/ech_sim/src/handoff.rs
crates/ech_sim/src/lib.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/relocation.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/battle_groups/tests.rs
crates/ech_sim/src/state/formation_advance.rs
crates/ech_sim/src/state/frontline_objective.rs
crates/ech_sim/src/state/handoff.rs
crates/ech_sim/src/state/handoff/review.rs
crates/ech_sim/src/state/handoff/tests.rs
crates/ech_sim/src/state/handoff/tests/player_orders.rs
crates/ech_sim/src/state/intelligence/observation/signals.rs
crates/ech_sim/src/state/relocation.rs
crates/ech_sim/src/state/relocation/batch.rs
crates/ech_sim/src/state/relocation/deployment.rs
crates/ech_sim/src/state/relocation/deployment/player.rs
crates/ech_sim/src/state/relocation/deployment/player/tests.rs
crates/ech_sim/src/state/relocation/march.rs
crates/ech_sim/src/state/relocation/player_march.rs
crates/ech_sim/src/state/relocation/tests.rs
crates/ech_sim/src/state/relocation/tests/march_tests.rs
crates/ech_sim/src/state/relocation/tests/player_march_tests.rs
crates/ech_sim/tests/formation_movement_v12.rs
docs/architecture.md
docs/evidence/formation-movement-v1-2/legacy-comparison-final.json
docs/evidence/formation-movement-v1-2/macro-corridor-probe.json
docs/formation-movement-v1-2-acceptance.md
docs/formation-movement-v1-2-performance.md
docs/formation-movement-v1-2.md
docs/images/formation-movement-v1-2/actions.png
docs/images/formation-movement-v1-2/advance.png
docs/images/formation-movement-v1-2/army.png
docs/images/formation-movement-v1-2/combined.png
docs/images/formation-movement-v1-2/compact.png
docs/images/formation-movement-v1-2/direct.png
docs/images/formation-movement-v1-2/held.png
docs/images/formation-movement-v1-2/independent.png
docs/images/formation-movement-v1-2/leave.png
docs/images/formation-movement-v1-2/ordered.png
docs/images/formation-movement-v1-2/organic.png
docs/images/formation-movement-v1-2/protected.png
docs/images/formation-movement-v1-2/queue.png
docs/images/formation-movement-v1-2/release.png
docs/images/formation-movement-v1-2/selection.png
tools/formation_movement_profile.ps1
```
