# Project Echelon · V1.1 verification commands

PowerShell sessions used the installed V3 files and offline Cargo cache.
The paths below refer to the local run. The isolated checkpoint directories
contain copies of historical fixtures. They are not distributed with the
branch. Each native runner requires a fresh output directory. Each block
assumes a fresh shell with the shared environment below. Command lines
are grouped by purpose, including repeated checks after corrections.

```powershell
$root='E:\Project-Echelon\target\tfa11'
$build="$env:TEMP\Project-Echelon-build\4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:ECH_V3_ASSET_DIR="E:\Project-Echelon\map-generation\output\northern-italy-v3"
$env:ECH_SAVE_DIRECTORY="$root\isolated\saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root\isolated\prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root\isolated"
$env:ECH_V31_LEGACY_CHECKPOINTS="$root\legacy"
$env:ECH_V1_OPPONENT_SAMPLE="$env:TEMP\ech-cux1-79647c9\pre-v1-saves\Opponent B 15024.echsave"
$env:ECH_TACTICAL_LEGACY="$root\active-legacy"
$env:ECH_TACTICAL_V11_LEGACY="$root/policy2"
```

## Integrated checks

The installed default stable alias lacked cargo-fmt. Formatting used the
installed stable Rust 1.98.0 toolchain. The direct rustfmt invocation includes
every file pulled in with a literal Rust include. Workspace builds used
the repository's default toolchain.

```powershell
$env:CARGO_BUILD_JOBS=6
$env:RUSTUP_TOOLCHAIN='1.98.0'
cargo fmt --all
rustfmt --edition 2024 crates/ech_app/src/frontline/authoring_tests.rs crates/ech_app/src/frontline/drawing_profile.rs crates/ech_sim/src/state/defensive_tests.rs crates/ech_sim/src/state/formation_reserve_tests.rs crates/ech_sim/src/state/command_hierarchy/preview/live_v11_tests.rs
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
Remove-Item Env:RUSTUP_TOOLCHAIN
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test -p ech_sim --test command_ux_stabilisation_movement -- --ignored --test-threads=1 --nocapture
cargo test --workspace --all-targets
$env:ECH_TACTICAL_V11_DRAWING_OUTPUT="$root/drawing-candidate.csv"
cargo test -p ech_app -- --test-threads=1 frontline
cargo test -p ech_app tactical_v11_rapid_drawing_profile -- --ignored --test-threads=1 --nocapture
cargo build --offline --locked -p ech_app
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker
cargo test --workspace --all-targets --exclude ech_app -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test --workspace --all-targets --exclude ech_app -- --ignored --test-threads=1 --skip _worker --skip pending_mixed_handoff_protects_parent_and_subordinate_leases --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_sim --test formation_movement_v12 -- --ignored --test-threads=1 --nocapture
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
cargo test --offline --locked --release -p ech_sim --test formation_movement_v12 -- --ignored --nocapture --test-threads=1
cargo test --release -p ech_app scenario_catalogue::reviews::tests::review_browser_model_timing -- --ignored --exact --nocapture
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
```

During integration the pre-production legacy digest caught a policy leak.
The mixed handoff test caught a shared lease problem. A diagnostic split
then reached the old unconditional wait assertion in the manual combat
test. The final complete non-app batch without the extra handoff exclusion
passed after the fixes and the compatible-transfer assertion update.
The revised breach and strength fixtures also passed. Release runs covered
multi-day cases and the parent-driven workers. The five archived national checkpoints, old opponent sample, earlier
point objectives and V1 policy-2 samples were supplied locally.
A later repeat of the app batch ran without the drawing output variable.
The other 29 passed. The drawing case passed on rerun with the required
path and all 16 non-timing rows matched the earlier run.

```powershell
$env:ECH_TACTICAL_V11_DRAWING_OUTPUT="$root/drawing-recheck.csv"
cargo test -p ech_app tactical_v11_rapid_drawing_profile -- --ignored --test-threads=1 --nocapture
```

The release build has existing diagnostics from disabled application probes.
The debug all-feature Clippy invocation treats warnings as errors.

## Actual game and rendered inputs

The runner uses copies of the corresponding debug executable from
`cargo build --offline --locked -p ech_app`. The baseline debug harness in
the detached verification tree asserts the historical failures. Its
installed map path was supplied by copying the checked runtime files into
that worktree. The `native-a` live case initially stopped at the required
transfer review. The `native-b` live cases perform that confirmation and
check retention. Desktop input used the separate temporary copy named
`physical.exe`.

```powershell
$env:ECH_FRONTLINE_PARTICIPATION_CAPTURE="$root/explicit-launch"
$env:ECH_STRATEGIC_WIDTH='1920'
cargo run -p ech_app -- --scenario=free-play --faction=A
```

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/depth-base.exe" -OutputDirectory "$root/native-base2" -Cases 'stable-depth-a','stable-depth-b'
& ./tools/command_ux_native.ps1 -Binary "$root/v11a.exe" -OutputDirectory "$root/native-a" -Cases 'stable-live-a','stable-border-a','stable-depth-a','stable-depth-b','stable-progress-a','stable-resistance-a','stable-resistance-b'
& ./tools/command_ux_native.ps1 -Binary "$root/v11b.exe" -OutputDirectory "$root/native-b" -Cases 'stable-live-a','stable-live-b','stable-border-b','tactical-piacenza','tactical-advance','tactical-group','tactical-live','tactical-border'
& ./tools/command_ux_native.ps1 -Binary "$root/v11c.exe" -OutputDirectory "$root/native-c" -Cases 'stable-border-a','stable-border-b','stable-tactical-flow-a','stable-tactical-flow-b'
& ./tools/command_ux_native.ps1 -Binary "$root/v11d.exe" -OutputDirectory "$root/native-d" -Cases 'stable-border-a','stable-border-b','stable-army-full-tray','stable-ux-active-transfer'
```

## Paired evidence

The initial run used clean integrated V1. The second used the working
candidate. In a detached V1 checkout the same test and example sources
were applied for measurement only. No simulation logic was backported.
The V1 capture variables apply only to the baseline verification shell.
The first drawing file uses CSV content despite the original scratch suffix.

```powershell
$env:ECH_TACTICAL_V11_BASELINE='1'
$env:ECH_TACTICAL_V11_CAPTURE='1'
$env:ECH_TACTICAL_V11_DRAWING_OUTPUT="$root/drawing-base.json"
New-Item -ItemType Directory -Force "$root/policy2" | Out-Null
cargo test --manifest-path "$root/verify/Cargo.toml" --offline --locked -p ech_sim --test tactical_v11_verification -- --ignored --test-threads=1 --nocapture --skip _worker
cargo test --manifest-path "$root/verify/Cargo.toml" --offline --locked -p ech_app tactical_v11_rapid_drawing_profile -- --ignored --test-threads=1 --nocapture
```

```powershell
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --example command_ux_sim_congestion --example intelligence_benchmark --example intelligence_baseline --example tactical_formation_profile --lib --tests -p ech_app --bin ech_app
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --example command_ux_sim_congestion --example intelligence_benchmark --example intelligence_baseline --example tactical_formation_profile --example piacenza_reserves --example tactical_point_sweep --lib --tests -p ech_app --bin ech_app
```

The following profile commands ran once with each build's release binaries
and its matching unit-test executable. The versions are `base` and
`candidate`. These commands were issued before switching to the next build.

```powershell
$ErrorActionPreference='Stop'
$stages=Get-ChildItem "$build/release/deps" -Filter 'ech_sim-*.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$examples="$build/release/examples"
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/$version.exe"
Copy-Item -LiteralPath "$examples/formation_movement_benchmark.exe" -Destination "$root/$version-movement.exe"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$root/tactical-$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet tactical -Repeats 2
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -StageExecutable $stages.FullName -OutputDirectory "$root/$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet all -Repeats 2
& ./tools/command_ux_render_profile.ps1 -Executable "$root/$version.exe" -OutputDirectory "$root/$version-render" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'battle','manual' -SampleTimeline
```

The paired transfer and point harnesses used the same source on the
original and updated libraries. The original binaries were linked with
rustc against the matching Cargo outputs. These run-local library names
will differ on another machine. Cargo can also build the examples in
each checkout.

```powershell
$deps="$build/release/deps"
$env:CARGO_MANIFEST_DIR="$PWD/crates/ech_sim"
function Get-ReleaseLibrary($name) { (Get-ChildItem $deps -Filter "lib$name-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName }
$core="$deps/libech_core-fa6224d2049cdcb0.rlib"
$sim="$root/libech_sim-v1.rlib"
function Build-ProjectTrial($path,$name) {
rustc --edition 2024 -C opt-level=3 -L "dependency=$deps" --extern "ech_sim=$sim" --extern "ech_core=$core" --extern "bincode=$(Get-ReleaseLibrary bincode)" $path -o "$root/$name.exe"
if ($LASTEXITCODE -ne 0) {throw "compile $name"}
}
Build-ProjectTrial 'crates/ech_sim/examples/tactical_point_sweep.rs' 'sweep-base'
& "$root/piacenza-base.exe" > "$root/piacenza-base.txt"
& "$root/sweep-base.exe" > "$root/sweep-base.csv"
& "$build/release/examples/tactical_point_sweep.exe" > "$root/sweep-candidate.csv"
if ($LASTEXITCODE -ne 0) {throw "sweep"}
& "$build/release/examples/piacenza_reserves.exe" > "$root/piacenza-candidate.txt"
& "$build/release/examples/tactical_point_sweep.exe" > "$root/sweep-final.csv"
& "$build/release/examples/piacenza_reserves.exe" > "$root/piacenza-final.txt"
$deps="$build/release/deps"
$env:CARGO_MANIFEST_DIR="$PWD/crates/ech_sim"
function Get-ReleaseLibrary($name) { (Get-ChildItem $deps -Filter "lib$name-*.rlib" | Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName }
$core="$deps/libech_core-fa6224d2049cdcb0.rlib"
$sim="$root/libech_sim-v1.rlib"
function Build-ProjectTrial($path,$name) {
rustc --edition 2024 -C opt-level=3 -L "dependency=$deps" --extern "ech_sim=$sim" --extern "ech_core=$core" --extern "serde=$(Get-ReleaseLibrary serde)" --extern "blake3=$(Get-ReleaseLibrary blake3)" --extern "serde_json=$(Get-ReleaseLibrary serde_json)" $path -o "$root/$name.exe"
if ($LASTEXITCODE -ne 0) {throw "compile $name"}
}
$path=New-Item -ItemType Directory -Force "$root/transfer-base-bin"
Build-ProjectTrial "crates/ech_sim/examples/formation_movement_benchmark.rs" 'transfer-base-bin/formation_movement_benchmark'
& "$root/transfer-base-bin/formation_movement_benchmark.exe" --divisions=20 --total-divisions=100 --active-transfers --trace --ticks=280 --repeats=1 "--output=$root/test-mass.json"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory "$root/transfer-base-bin" -OutputDirectory "$root/transfers-base" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet transfers -Repeats 2
$ErrorActionPreference='Stop'
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory "$build/release/examples" -OutputDirectory "$root/transfers-candidate" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet transfers -Repeats 2
python -B tools/tactical_v11_compare.py "$root" "docs/evidence/tactical-formation-v11/reliability.json"
```

## Release comparisons

The tactical and render commands passed. The original strict simulation
comparator stopped at Breakthrough for fresh deployments. Its equality
rules remain unchanged. The first draft of the additional comparison also
detected the Army attack difference. The independent policy control below
uses the original strict script.

```powershell
python -B tools/tactical_formation_compare.py "$root/tactical-base" "$root/tactical-candidate" "$root/tactical.json"
python -B tools/command_ux_sim_compare.py "$root/base" "$root/candidate" "$root/comparison.json"
python -B tools/analyse_command_ux_render_profile.py "$root/base-render" "$root/candidate-render"
```

A temporary detached V1.1 checkout at 20614f5 used a single test change.
The body of `sector_rear_staging_eligible` in
`crates/ech_sim/src/state/reserve_formations.rs` returned `false` and
its unused argument was named `_faction`. This forces policy 2 when
creating a line. No shipped file has this change. All frontage and
intelligence workloads were rerun there. The unchanged candidate march,
choke and congestion results were included as recorded.

```powershell
git worktree add --detach "$root/control" 20614f5
# Apply the test-only change described above in the detached checkout.
$ErrorActionPreference='Stop'
$env:CARGO_BUILD_JOBS=6
cargo build --manifest-path "$root/control/Cargo.toml" --offline --locked --release -p ech_sim --tests --example intelligence_benchmark --example intelligence_baseline
if ($LASTEXITCODE -ne 0) {throw "Control build"}
$stages=Get-ChildItem "$build/release/deps" -Filter 'ech_sim-*.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
$stages.FullName
$examples="$build/release/examples"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -StageExecutable $stages.FullName -OutputDirectory "$root/controlled/active" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet fronts -Repeats 2
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$root/controlled/intel" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet intelligence -Repeats 2
Get-ChildItem "$root/candidate" -File | Where-Object Name -Match '^(congestion-|march-|choke-|process.csv)' | Copy-Item -Destination "$root/controlled"
python -B tools/command_ux_sim_compare.py "$root/base" "$root/controlled" "$root/control-check.json"
```

The supplementary report checks the control against V1 before comparing
the actual shipped candidate. It verifies within-build repeatability and
reports the cross-policy work and digest differences. It retains strict
comparison of the other cases and all ending queues.

```powershell
python -B tools/tactical_v11_fronts.py "$root/base" "$root/candidate" "$root/controlled" "$root/comparison.json"
```

The published regression report combines four identical copies of the
same process CSV into one memory table. Render summaries use the captured
frame and memory CSVs and manual checkpoint log. The original presentation
and simulation samples stay under the local measurement directory.

The normal optimized build was restored after removing the detached
control. All 12 intelligence comparisons matched the candidate.

```powershell
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --example command_ux_sim_congestion --example intelligence_benchmark --example intelligence_baseline --example tactical_formation_profile --example piacenza_reserves --example tactical_point_sweep --lib --tests -p ech_app --bin ech_app
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory "$build/release/examples" -OutputDirectory "$root/restored" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet intelligence -Repeats 2
python -B -c "import sys; sys.path.insert(0,'tools'); from pathlib import Path; import command_ux_sim_compare as c; d={}; c.compare_intelligence(Path(sys.argv[1]),Path(sys.argv[2]),d); print(len(d),'cases equal')" "$root/candidate" "$root/restored"
```
