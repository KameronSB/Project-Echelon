# Project Echelon · Formation Movement V1.1 verification

[Controls and playable examples](formation-movement-v1-1.md) ·
[Simulation benchmarks and replay hashes](formation-movement-v1-1-performance.md)

## Reproduction and result

The baseline was a clean local and remote `main` at
`93e9ec3705e64c3a611576fc0efa31323e8ecd35`. The development branch was
`Formation-Movement-V1.1`. An isolated V1 debug build changed only the
capture driver. It clicked the physical HQ once, completed a double-click
and then clicked the same friendly terrain target used by the advanced
review. V1 cleared the Division selection. The simulation matched its
pre-click snapshot and the command queue was empty.

In V1.1 the same type of completed gesture retains the formation and admits
a march without a dialog. The native driver checks the new plan ID, every
admitted owner and the selected formation. Shift-click queues through
`AppendFormationMarch`. The next ordinary click replaces the plan.
A rejected replacement, a changed review or a protected source HQ cannot
release the old march. Live movement and contact still own step execution.

| Native evidence | What was observed |
| --- | --- |
| [Division](images/formation-movement-v1-1/direct.png) | Direct left-click in Auto with the inspector open and no Relocate panel. |
| [Queued leg](images/formation-movement-v1-1/queued.png) | Shift adds a stop after the earlier arrival and cancellation exercise. |
| [Organic Regiment](images/formation-movement-v1-1/organic.png) | Three physical Battalions moving in Formations view. The parent HQ stays outside the plan. |
| [Exclusions](images/formation-movement-v1-1/protected.png) | Eight Battalions and an HQ ready. A-01 retains its player order. |
| [Army reporting change](images/formation-movement-v1-1/army.png) | Country B receives a named Corps assignment and a paused receipt. |
| [Independence](images/formation-movement-v1-1/independent.png) | U returns the Division to Independent Commands. The Army loses exactly nine Battalions. |
| [Corps HQ](images/formation-movement-v1-1/hq.png) | Ctrl-right on a separate physical HQ assigns the selection. Repeating on the immediate superior unassigns it. |
| [Reloaded withdrawal](images/formation-movement-v1-1/pending.png) | The original report, blocking relocation, deadline and cancellation remain visible. |

The renderer ran on Windows with actual Bevy window, camera, UI and picking
systems. The probes inject Bevy button, key, focus and cursor events. They do
not establish hand-operated desktop input. They use normal country commands
for setup and can focus the camera or advance a fixture to expose a physical
HQ. The screenshots are native RGB frames encoded as PNG without rescaling.

* The pointer route switches from 1920 × 1080 at 100% to 1280 × 720 at
  125%. Separate Division, Brigade, independent Regiment and organic
  Regiment routes cover Auto, Tactical, Macro and Formations respectively.
* The rapid and pending handoff paths ran for Country A at the wide size
  and Country B at the compact size. A merged HQ face cannot choose a
  superior. The route uses a normal movement order to separate a command
  post before testing its physical counter.
* The V2 shared-stack route passed 25 checkpoints covering exact selection,
  view changes, Corps and Army creation, clock input and the Ctrl-right
  order guard. Its driver now reopens the list after an inspector resize
  and resolves the toolbar action by identity because the shelf shares its
  caption. The browser route scrolls through the expanded review list to
  Milan. The session test checks all 48 openings and a fresh Free Play start.
* The Brigade route checks invalid terrain, arrival, cancellation in transit,
  manual override and an interrupted plan. One concurrent run missed its
  timed double-click. The isolated rerun passed, as did the earlier native
  run. The production double-click interval was unchanged.

## Team and integration

The four specialists used GPT-6.2 Sol at High reasoning
(`gpt-6.2-sol`, `high`). No fallback or nested delegation was used.
Read-only audits preceded the common command contracts and isolated edits.
The lead integrated the reviewed changes into the development branch.

| Responsibility | Work |
| --- | --- |
| A · Movement | Shared deployment, organic anchors, replacement and append ownership, serialization and movement regressions. |
| B · Hierarchy | Assignment validation, balanced Army destinations, independent reporting and pending handoff tests. |
| C · Bevy | Completed gesture routing, direct preview, shortcuts, transfer review, receipts and UI tests. |
| D · Independent review | V1 baseline, destination index, benchmark fixtures, save and trace comparisons. Reviewed authority, replacement, queued ownership, deterministic allocation and derived index restoration. |
| Lead | Reproduced the defect, resolved shared interfaces, integrated code and protected older leases, built playable openings and native evidence, ran final verification and prepared publication. |

## Boundaries

Only the final waypoint is reserved. Intermediate steps still need capacity
and friendly control when traversed. A later leg may stall. No automatic
route to hostile terrain or admission to an active offensive is implied.
The rapid path requires a supported physical command HQ. HQ-less organic
Regiments use a coordinate only for marching. The mixed Army distribution
is covered by correctness tests. The paired mass-transfer benchmark measures
the common handoff path. No macro routing graph, new dependencies, regenerated
map, new scenario ID or networking was introduced.

## Release frames

Six separate runs used the 1920 × 1080 two-Division Free Play opening,
240 frames each. The existing room benchmark spends 60 frames each on
the initial view, panning, OOB queries and running at speed four. Frames
are wall-clock samples. Simulation tick counts therefore vary slightly.
No tests or builds were running during the paired capture set.

The table follows execution order. Times are nearest-rank median, p95,
p99 and maximum in milliseconds. The two columns use `inter_frame_ns`
and `schedule_wall_ns` from the timing CSV.

| Build and pass | Frame interval | Schedule time | Ticks | Peak backlog |
| --- | --- | --- | ---: | ---: |
| V1-a | 6.212 / 11.338 / 12.103 / 13.409 | 3.710 / 4.926 / 8.352 / 11.910 | 12 | 0 |
| V1.1-a | 6.214 / 7.232 / 7.945 / 9.965 | 3.272 / 4.637 / 7.147 / 7.691 | 11 | 0 |
| V1.1-b | 6.283 / 11.275 / 13.979 / 16.484 | 4.097 / 5.453 / 6.225 / 9.787 | 11 | 0 |
| V1-b | 6.195 / 6.915 / 7.912 / 10.678 | 3.303 / 5.388 / 6.828 / 8.168 | 12 | 0 |
| V1-c | 6.228 / 11.329 / 12.046 / 14.785 | 3.414 / 4.644 / 6.150 / 9.327 | 11 | 0 |
| V1.1-c | 6.245 / 10.700 / 12.250 / 12.554 | 4.122 / 6.225 / 6.996 / 8.005 | 13 | 0 |

The middle of the three median frame intervals was 6.212 ms in V1 and
6.245 ms in V1.1. The slowest observed V1.1 frame reached 16.484 ms.
The corresponding median of schedule medians rose from 3.414 to 4.097 ms.
These short samples show variation and no accumulated tick backlog.
They do not establish a renderer speedup.

At 200 Divisions the separate-lane preview examined zero inbound IDs
compared with 199,000 in V1, with the same 81,700 route nodes. The median
time per preview fell from 0.901 ms to 0.784 ms. The median complete
redirect fell from 1.983 ms to 1.675 ms. The shared choke, mass transfer,
400-Division and memory results are in the
[paired report](formation-movement-v1-1-performance.md).
The two V1 movement checkpoints continued identically for 256 ticks.
All three unchanged V3 traces matched across 1,803 states.

## Verification results

| Check | Result |
| --- | --- |
| Format and compile | Workspace fmt, all 39 directly included files, all-target check and all-feature Clippy with warnings denied passed. |
| Standard tests | 1,848 passed, 112 marked ignored in the default run, zero failures across 42 test binaries. |
| Opt-in tests | 78 primary tests in the filtered workspace run, one 30-day roster test, five app measurements, 13 release integration tests and five release frontage profiles passed. |
| Scoped regressions | 68 simulation checks, 19 application checks including playable openings and 18 final application checks passed. The macro and overview filters passed 32 and 22 respectively. |
| Native app | Debug and release builds passed. All named native routes passed after the driver corrections and isolated rerun described above. |
| Map tools | Default help, V3 validation and grid contract passed. The 2,230 cells, 16 parents and 247 canonical river edges were read without regeneration. The existing warning for 66 unresolved candidate sides remains. Mandatory Po topology is complete. |

Counts overlap. Four release integration cases also ran in the filtered
workspace suite. The 112 opt-in entries include 13 worker entry points
and the reference checkpoint generator. Workers are exercised through
their parent tests. The generator was deliberately excluded to preserve
the five historical references. The release app build emitted 31 warnings
about unused imports and code in the configuration without debug probes.
The required development-profile Clippy command passed. An earlier Clippy
run caught a transient UI type mismatch, corrected before the final runs.

## Commands

The verification used the checked-in lockfile, the installed Rust 1.98.0
toolchain and cached dependencies. Output redirection and temporary
executable names are normalized below. The checkout was on E: and builds,
saves, preferences and captures were isolated in temporary storage on C:.
The fixture paths below refer to retained local reference saves.

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
$root="$env:TEMP/ech-fm11-93e9ec3"
$env:CARGO_TARGET_DIR="$env:TEMP/Project-Echelon-build/4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$env:ECH_SAVE_DIRECTORY="$root/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root/tests"
$env:ECH_V1_OPPONENT_SAMPLE=(Get-ChildItem 'E:/Project-Echelon/target/operational-ai-v2/b-before-saves' -Filter *.echsave | Select-Object -First 1).FullName
$env:ECH_V31_LEGACY_CHECKPOINTS='E:/Project-Echelon/target/ai31/perf/checkpoints'
New-Item -ItemType Directory -Force -Path $env:ECH_TEST_ARTIFACT_DIRECTORY,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
cargo fmt --all
cargo fmt --all -- --check
"format $LASTEXITCODE"
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"include count $($files.Count)"
rustfmt --edition 2024 --check $files
"includes $LASTEXITCODE"
cargo build --offline --locked -p ech_app
cargo build --offline --locked --release -p ech_app
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test --offline --locked -p ech_sim --lib --test command_reinforcement --test formation_movement -- --include-ignored --test-threads=1 handoff rapid_ relocation formation_march destination_reservation
cargo test -p ech_app -- --include-ignored --test-threads=1 rapid_ relocation direct_formation_click gameplay_review_pauses_every_opening
cargo test -p ech_app -- --test-threads=1 rapid_ relocation direct_formation_click
cargo test --workspace --all-targets -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_app -- --ignored --test-threads=1 --nocapture measurement measure_save_load_idle
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
git diff --check
```

### Native commands

Use fresh PowerShell sessions with the paths above for each block. The
drivers ran in separate processes. Run the following after building the
debug app. The reproduction used the same `pointer` settings on V1 with
the driver-only change recorded locally in `target/fm11/evidence/repro.patch`.
The V1 worktree read an unchanged copy of the existing V3 package.

```powershell
Copy-Item "$env:CARGO_TARGET_DIR/debug/ech_app.exe" "$root/app.exe"
$failed=0
foreach ($case in 'rapidB','rapidA','march-army','march-corps','march-pending','march-single','march-repeat','march-duty','march-full','pointer','direct-march-direct','direct-march-brigade','direct-march-regiment','direct-march-organic','handoffB','handoffA','legacy','browser','stack') {
$dir="$root/review-$case"
$env:ECH_SAVE_DIRECTORY="$dir-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
foreach ($variable in 'ECH_FORMATION_MARCH_CAPTURE','ECH_REVIEW_BROWSER_CAPTURE','ECH_FRONTAGE_REVIEW','ECH_MARCH_REVIEW_CAPTURE','ECH_RELOCATION_CAPTURE','ECH_REINFORCEMENT_CAPTURE','ECH_RAPID_ROUTE','ECH_HANDOFF_ROUTE','ECH_HANDOFF_PENDING','ECH_REINFORCEMENT_SCALE','ECH_REINFORCEMENT_COUNTRY','ECH_REINFORCEMENT_CORPS_FIRST','ECH_COMMAND_INPUT_CAPTURE','ECH_COMMAND_INPUT_FIXTURE') {
[Environment]::SetEnvironmentVariable($variable,$null,'Process')
}
$env:ECH_STRATEGIC_WIDTH='1920'
$arguments=@('--scenario=free-play','--faction=A')
if ($case -like 'rapid*' -or $case -like 'handoff*') {
$env:ECH_REINFORCEMENT_CAPTURE=$dir
if ($case -like 'rapid*') { $env:ECH_RAPID_ROUTE='1' } else { $env:ECH_HANDOFF_ROUTE='1'; $env:ECH_HANDOFF_PENDING='1' }
if ($case -like '*B') { $env:ECH_REINFORCEMENT_COUNTRY='B';$env:ECH_STRATEGIC_WIDTH='1280';$env:ECH_REINFORCEMENT_SCALE='1.25' }
} elseif ($case -eq 'pointer') { $env:ECH_FORMATION_MARCH_CAPTURE=$dir }
elseif ($case -like 'direct-*') { $env:ECH_FRONTAGE_REVIEW=$case.Substring(7); $env:ECH_FORMATION_MARCH_CAPTURE=$dir }
elseif ($case -eq 'browser') { $env:ECH_REVIEW_BROWSER_CAPTURE=$dir; $arguments=@() }
elseif ($case -eq 'legacy') { $env:ECH_RELOCATION_CAPTURE=$dir }
elseif ($case -eq 'stack') { $env:ECH_COMMAND_INPUT_CAPTURE=$dir;$env:ECH_COMMAND_INPUT_FIXTURE='stack';$arguments=@('--scenario=italy') }
else { $env:ECH_FRONTAGE_REVIEW=$case; $env:ECH_MARCH_REVIEW_CAPTURE=$dir }
& "$root/app.exe" @arguments *> "$dir.log"
"Run $case exited $LASTEXITCODE"
if ($LASTEXITCODE) {$failed++; Get-Content "$dir.log" -Tail 10} else { Get-Content "$dir.log" -Tail 2 }
}
if ($failed) { throw "$failed native routes failed" }
```

The release comparison used the ordinary V1 and integrated V1.1 release
executables, copied to `$root/v1.exe` and `$root/v11.exe` after their builds.
The baseline app used `cargo build --offline --locked --release -p ech_app`
in the detached baseline worktree with
`CARGO_TARGET_DIR=E:/Project-Echelon/target/v21/build`.

```powershell
$failed=0
foreach ($case in 'v1-a','v11-a','v11-b','v1-b','v1-c','v11-c') {
    $exe=$case.Split('-')[0]
    $dir="$root/frames-$case"
    $env:ECH_SAVE_DIRECTORY="$dir-saves"
    $env:ECH_HUD_PREFS_DIRECTORY="$dir-prefs"
    $env:ECH_STRATEGIC_WIDTH='1920'
    New-Item -ItemType Directory -Force -Path $dir,$env:ECH_SAVE_DIRECTORY,$env:ECH_HUD_PREFS_DIRECTORY | Out-Null
    $env:ECH_TIMING_AUTOSTART='1'
    $env:ECH_ROOM_BENCH='1'
    $env:ECH_FREE_PLAY_SIDE='A'
    $env:ECH_TIMING_CAPTURE=$dir
    $env:ECH_FRONTAGE_REVIEW='march-two'
    & "$root/$exe.exe" --scenario=free-play --faction=A *> "$dir.log"
    "frames $case $LASTEXITCODE"
    if ($LASTEXITCODE) { $failed++; Get-Content "$dir.log" | Select-Object -Last 6 }
}
exit $failed
```

## Changed files

All paths are relative to the repository root.

```text
README.md
crates/ech_app/src/clock.rs
crates/ech_app/src/clock/receipts.rs
crates/ech_app/src/command_input_probe.rs
crates/ech_app/src/hierarchy_input/gesture.rs
crates/ech_app/src/hud/strategic/reinforcement_probe.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/handoff.rs
crates/ech_app/src/hud/strategic/reinforcement_probe/rapid.rs
crates/ech_app/src/hud_probe.rs
crates/ech_app/src/personnel_ui.rs
crates/ech_app/src/personnel_ui/handoff.rs
crates/ech_app/src/personnel_ui/handoff/briefing.rs
crates/ech_app/src/personnel_ui/manager.rs
crates/ech_app/src/personnel_ui/rapid.rs
crates/ech_app/src/personnel_ui/tests/organisation.rs
crates/ech_app/src/relocation.rs
crates/ech_app/src/relocation/march.rs
crates/ech_app/src/relocation_probe.rs
crates/ech_app/src/relocation_probe/march.rs
crates/ech_app/src/scenario_browser_tests.rs
crates/ech_app/src/scenario_catalogue/reviews.rs
crates/ech_app/src/selection.rs
crates/ech_app/src/session.rs
crates/ech_app/src/toolbar.rs
crates/ech_sim/examples/formation_movement_benchmark.rs
crates/ech_sim/src/command_authority.rs
crates/ech_sim/src/free_play/march_review.rs
crates/ech_sim/src/handoff.rs
crates/ech_sim/src/orders.rs
crates/ech_sim/src/relocation.rs
crates/ech_sim/src/state.rs
crates/ech_sim/src/state/containment.rs
crates/ech_sim/src/state/defensive.rs
crates/ech_sim/src/state/fallback.rs
crates/ech_sim/src/state/handoff.rs
crates/ech_sim/src/state/handoff/rapid.rs
crates/ech_sim/src/state/handoff/review.rs
crates/ech_sim/src/state/handoff/tests.rs
crates/ech_sim/src/state/intelligence/observation/signals.rs
crates/ech_sim/src/state/movement_reservations.rs
crates/ech_sim/src/state/offensive_reserves.rs
crates/ech_sim/src/state/offensive_safety.rs
crates/ech_sim/src/state/persistence.rs
crates/ech_sim/src/state/personnel_command/transfer.rs
crates/ech_sim/src/state/relocation.rs
crates/ech_sim/src/state/relocation/deployment.rs
crates/ech_sim/src/state/relocation/deployment/tests.rs
crates/ech_sim/src/state/relocation/march.rs
crates/ech_sim/src/state/relocation/tests.rs
crates/ech_sim/src/state/relocation/tests/march_tests.rs
crates/ech_sim/src/state/reserve_formations.rs
crates/ech_sim/tests/command_reinforcement.rs
docs/architecture.md
docs/command-input-compatibility-v1.md
docs/formation-movement-v1-1-acceptance.md
docs/formation-movement-v1-1-performance.md
docs/formation-movement-v1-1.md
docs/images/formation-movement-v1-1/army.png
docs/images/formation-movement-v1-1/direct.png
docs/images/formation-movement-v1-1/hq.png
docs/images/formation-movement-v1-1/independent.png
docs/images/formation-movement-v1-1/organic.png
docs/images/formation-movement-v1-1/pending.png
docs/images/formation-movement-v1-1/protected.png
docs/images/formation-movement-v1-1/queued.png
docs/save-load-v1.md
tools/formation_movement_profile.ps1
```
