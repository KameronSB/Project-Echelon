# Project Echelon · V1.2 verification commands

The [acceptance matrix](../../tactical-formation-ai-v12-acceptance.md)
reports the results. These are the PowerShell verification commands, grouped
by purpose. Repeated runs share the same command. The saved logs add
timestamps and capture stdout and stderr. The paths and Rust artifact hashes
identify this machine. Use a fresh scratch directory per trial. The historical
saves and installed map are external inputs. No player save was overwritten.

## Environment

Each block begins from the repository root with these settings. Formatting used
the installed stable 1.98.0 toolchain. Release build artifacts and native
probes use the workspace toolchain and offline cache.

```powershell
$root='E:\Project-Echelon\target\tfa12'
$build="$env:TEMP\Project-Echelon-build\4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:ECH_V3_ASSET_DIR="E:\Project-Echelon\map-generation\output\northern-italy-v3"
$env:ECH_SAVE_DIRECTORY="$root\isolated\saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root\isolated\prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root\isolated"
$env:ECH_V31_LEGACY_CHECKPOINTS="E:\Project-Echelon\target\tfa11\legacy"
$env:ECH_V1_OPPONENT_SAMPLE="$env:TEMP\ech-cux1-79647c9\pre-v1-saves\Opponent B 15024.echsave"
$env:ECH_TACTICAL_LEGACY="E:\Project-Echelon\target\tfa11\active-legacy"
$env:ECH_TACTICAL_V11_LEGACY="E:\Project-Echelon\target\tfa11\policy2"
$env:CARGO_BUILD_JOBS=6
$env:ECH_TACTICAL_V12_LEGACY="$root/policy3"
```

## Preflight and provenance

The local and remote main refs agreed at b26503b65ceb9899effb5b2d28f8be02ea160185.
The reviewed V1.1 parent was 308cb576e3fe19f7d4e9a40eb1e6658d8770a991.
The simulation, GUI and verification audits ran separately. Four detached
worktrees under the scratch root were reserved for authority, cohesion,
control and verification. The fifth tree, scale, was for baseline measurement
only. No worktree was merged into main.

```powershell
git status --short --branch
git branch --show-current
git worktree list
git ls-remote origin refs/heads/main refs/heads/Tactical-Formation-AI-V1.2
git switch -c Tactical-Formation-AI-V1.2 main
```

## Baseline profiles

The full release build used the clean main tree, before the feature changes.
The exact test program comes from Cargo's JSON. Each case runs in a separate
worker. The command selects four active and transfer sizes, all regression
workloads, six battle views, a manual camera and browser trace and the paired
96-case tactical sweep.

```powershell
$version='base'
$ErrorActionPreference='Stop'
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --example command_ux_sim_congestion --example intelligence_benchmark --example intelligence_baseline --example tactical_formation_profile --example piacenza_reserves --example tactical_point_sweep --lib --tests -p ech_app --bin ech_app --message-format=json > "$root/build-$version.jsonl"
if ($LASTEXITCODE -ne 0) {throw "Baseline build failed"}
$stages=Get-Content "$root/build-$version.jsonl" | Select-String -SimpleMatch '"name":"ech_sim"' | ForEach-Object { $_.Line | ConvertFrom-Json } | Where-Object { $_.target.name -eq 'ech_sim' -and $_.profile.test -and $_.executable } | Select-Object -First 1
if (!$stages) {throw "Missing exact simulation test path"}
$stages.executable
Copy-Item -LiteralPath $stages.executable -Destination "$root/$version-stages.exe"
$examples="$build/release/examples"
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/$version.exe"
Copy-Item -LiteralPath "$examples/formation_movement_benchmark.exe" -Destination "$root/$version-movement.exe"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$root/tactical-$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet tactical -Repeats 2
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -StageExecutable "$root/$version-stages.exe" -OutputDirectory "$root/$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet all -Repeats 2
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$root/transfers-$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet transfers -Repeats 2
& ./tools/command_ux_render_profile.ps1 -Executable "$root/$version.exe" -OutputDirectory "$root/$version-render" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'battle','manual' -SampleTimeline
& "$examples/tactical_point_sweep.exe" > "$root/sweep-$version.csv"
if ($LASTEXITCODE -ne 0) {throw "Sweep failed"}
```

### Baseline reproduction

The [instrumentation diff](v11-probe.patch) applies to the original V1.1
stability probe. Only that debug route was needed to observe the failed
click. The candidate uses the new live routes. The old refusal assertion
is absent from production. The old test was built in the baseline checkout
and saved as probe-base.exe before integration.

```powershell
cargo build --offline --locked -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/probe-base.exe"
$run='initial-baseline'
$env:ECH_FORMATION_MARCH_CAPTURE="$root/$run"
$env:ECH_STABILITY_ROUTE='v12-piacenza-baseline'
$env:ECH_STRATEGIC_WIDTH='1920'
New-Item -ItemType Directory -Path "$root/$run" | Out-Null
$proc = Start-Process -FilePath "$root/probe-base.exe" -WindowStyle Hidden -PassThru -ArgumentList '--scenario=free-play','--faction=A' -RedirectStandardOutput "$root/$run.out" -RedirectStandardError "$root/$run.log"
if (!$proc.WaitForExit(240000)) { if (!$proc.HasExited) { $proc.Kill() }; throw 'Bounded probe timed out' }
Get-Content "$root/$run.log" -Tail 8
if ($proc.ExitCode -ne 0) {throw 'baseline probe'}
```

### Physical baseline

The detached baseline used the same opt-in roster hook in personnel_ui,
simulation and timing_capture. The 20k timer was extended after the first
trial ended at 544 frames. The runner rejected truncated or competing trials.
The three smaller captures and the complete 20k rerun are the published set.

```powershell
cargo build --offline --locked --release --manifest-path "$root/scale/Cargo.toml" -p ech_app --bin ech_app
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/scale-base.exe"
$version='base'
$ErrorActionPreference='Stop'
foreach ($size in 1000,5000,10000,20000) {
 & ./tools/command_ux_render_profile.ps1 -Executable "$root/scale-$version.exe" -OutputDirectory "$root/physical-$version/$size" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'manual' -SampleTimeline -PhysicalUnits $size
 if (!(Select-String -LiteralPath "$root/physical-$version/$size/manual/stderr.log" -SimpleMatch "native timing roster of $size physical units")) {throw "Wrong roster size $size"}
 $f = Get-ChildItem "$root/physical-$version/$size/manual" -Filter 'ech-*.csv' | Select-Object -First 1
 if (!$f -or (Import-Csv -LiteralPath $f.FullName).Count -ne 600) {throw "Scale capture $size incomplete"}
 Write-Output "Verified $size"
}
```


```powershell
$version='base'
$ErrorActionPreference='Stop'
Copy-Item -LiteralPath crates/ech_app/src/timing_capture.rs -Destination "$root/scale/crates/ech_app/src/timing_capture.rs"
cargo build --offline --locked --release --manifest-path "$root/scale/Cargo.toml" -p ech_app --bin ech_app
if ($LASTEXITCODE -ne 0) {throw 'scale build'}
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/scale-base.exe"
$ErrorActionPreference='Stop'

$version='base'
$ErrorActionPreference='Stop'
foreach ($size in 20000) {
 & ./tools/command_ux_render_profile.ps1 -Executable "$root/scale-$version.exe" -OutputDirectory "$root/physical-complete-$version/$size" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'manual' -SampleTimeline -PhysicalUnits $size
 if (!(Select-String -LiteralPath "$root/physical-complete-$version/$size/manual/stderr.log" -SimpleMatch "native timing roster of $size physical units")) {throw "Wrong roster size $size"}
 $f = Get-ChildItem "$root/physical-complete-$version/$size/manual" -Filter 'ech-*.csv' | Select-Object -First 1
 if (!$f -or (Import-Csv -LiteralPath $f.FullName).Count -ne 600) {throw "Scale capture $size incomplete"}
 Write-Output "Verified $size"
}
```

### Legacy fixture

This one-time capture used the unmodified V1.1 release libraries. The
following command is recorded for provenance. Do not set the capture flag
for comparisons. Later runs only read the original files.

```powershell
$deps="$build/release/deps"
$env:CARGO_MANIFEST_DIR="$PWD/crates/ech_sim"
$env:ECH_TACTICAL_V12_CAPTURE='1'
rustc --edition 2024 --test -C opt-level=3 -L "dependency=$deps" --extern "ech_sim=$deps/libech_sim-4ee33425bf32ec5d.rlib" --extern "ech_core=$deps/libech_core-fa6224d2049cdcb0.rlib" --extern "bincode=$deps/libbincode-309b4ec3d032d5ac.rlib" --extern "serde_json=$deps/libserde_json-43be50345e42c37e.rlib" crates/ech_sim/tests/tactical_v11_verification.rs -o "$root/legacy3.exe"
if ($LASTEXITCODE -ne 0) {throw 'legacy capture build failed'}
& "$root/legacy3.exe" --ignored --exact tactical_v12_legacy_policy_three --nocapture
```

## Integrated code and asset checks

All workspace checks below passed after corrections. The two passes
include the final card change, then the test-only rapid chooser update.
The macro and overview filters passed. The map tool's default, validate
and grid-contract invocations succeeded without regenerating the map.

```powershell
$env:CARGO_BUILD_JOBS=4
$env:RUSTUP_TOOLCHAIN='1.98.0'
cargo fmt --all
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
cargo fmt --all -- --check
Remove-Item Env:RUSTUP_TOOLCHAIN
cargo build --offline --locked -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/pilot5.exe" -ErrorAction Stop
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
$env:ECH_TACTICAL_V11_DRAWING_OUTPUT="$root/drawing-final.csv"
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker
```


```powershell
cargo build --offline --locked -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/pilot6.exe" -ErrorAction Stop
$env:RUSTUP_TOOLCHAIN='1.98.0'
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
cargo fmt --all -- --check
Remove-Item Env:RUSTUP_TOOLCHAIN
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```


```powershell
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo run -p ech_mapgen
cargo run -p ech_mapgen --locked -- validate map-generation/output/northern-italy-v3
cargo run -p ech_mapgen --locked -- grid-contract
```

### Focused checks during integration

Early runs identified a partition Option conversion, an obsolete save
version assertion, the initial delegated admission and restore issues,
an integer type in the live-side probe and UI visibility of the viewport.
The isolated persistence pass also caught the changed first unsupported
save version. The integrated tests below supersede the drafts.

```powershell
cargo test -p ech_sim --test tactical_advance_authority -- --ignored --nocapture --test-threads=1
cargo test -p ech_sim --test tactical_formation -- --include-ignored --nocapture --test-threads=1 --skip _worker
cargo build --offline --locked -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/pilot2.exe" -ErrorAction Stop
cargo test -p ech_sim --test tactical_advance_authority -- --ignored --nocapture --test-threads=1
cargo build --offline --locked -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/pilot3.exe" -ErrorAction Stop
cargo test -p ech_sim --test tactical_advance_authority --test tactical_v11_verification -- --ignored --nocapture --test-threads=1 --skip _worker
cargo test -p ech_app direct_loan -- --nocapture --test-threads=1
cargo test -p ech_app review_browser -- --nocapture --test-threads=1
$env:RUSTUP_TOOLCHAIN='1.98.0'
cargo fmt --all
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
rustfmt --edition 2024 --check $files
cargo fmt --all -- --check
Remove-Item Env:RUSTUP_TOOLCHAIN
cargo test -p ech_sim --test tactical_advance_authority --test tactical_formation --test tactical_v11_verification -- --ignored --nocapture --test-threads=2 --skip _worker
cargo test -p ech_sim --lib cohesive_breakthrough_cannot_widen_outside_reviewed_lane -- --ignored --nocapture
cargo build --offline --locked -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/pilot4.exe" -ErrorAction Stop
cargo test -p ech_sim --test command_ux_stabilisation_movement transfer_review_keeps_the_original_march -- --ignored --nocapture
```

Further focused checks in the respective isolated trees included

```powershell
cargo test -p ech_sim --lib handoff -- --nocapture --test-threads=1
cargo test -p ech_sim --lib point_objective -- --nocapture --test-threads=1
cargo test -p ech_sim --lib persistence -- --nocapture --test-threads=1
cargo test -p ech_sim --test tactical_formation tactical_v12 -- --ignored --nocapture --test-threads=2
cargo test -p ech_sim --lib directed_tactical_lane -- --nocapture
cargo test -p ech_sim --lib cohesive_breakthrough_cannot_widen_outside_reviewed_lane -- --ignored --nocapture
cargo clippy -p ech_sim --lib --all-features -- -D warnings
```

### Opt-in campaigns and replay

The split skips long cases only in the first pass. Parent tests launch
the process workers with their required inputs. The historical checkpoint
writer is deliberately excluded. The app opt-in pass is in the first
integrated block above.

```powershell
$env:CARGO_BUILD_JOBS=3
cargo test --workspace --all-targets --exclude ech_app -- --ignored --test-threads=1 --skip _worker --skip free_play_frontage_ --skip manual_free_play --skip both_openings --skip thirty_days --skip pending_country_work --skip pending_handoff_and_temporary_loan_survive_opponent_reload_and_takeover --skip delayed_counteroffensive --skip measurement --skip measure_save_load_idle --skip adaptive_both_countries_restore_due_reviews_and_takeover --skip capture_historical_free_play_checkpoints --skip historical_free_play_checkpoints_replay_in_new_processes --skip v31_both_countries_replay_pending_reviews_and_active_orders
cargo test -p ech_sim --lib free_play_v3_opening_roster_has_thirty_days -- --ignored --test-threads=1
cargo test -p ech_sim --test formation_movement_v12 -- --ignored --test-threads=1 --nocapture
```


```powershell
$env:CARGO_BUILD_JOBS=4
cargo test --offline --locked --release -p ech_sim --test operational_ai_v31 --test autonomous_opponent --test strength_reviews --test formation_movement -- --ignored --nocapture --test-threads=1 --skip free_play_replay_worker --skip capture_historical_free_play_checkpoints
cargo test --offline --locked --release -p ech_sim --lib free_play_frontage_ -- --ignored --nocapture --test-threads=1
cargo test --offline --locked --release -p ech_sim --test formation_movement_v12 -- --ignored --nocapture --test-threads=1
cargo test --release -p ech_app scenario_catalogue::reviews::tests::review_browser_model_timing -- --ignored --exact --nocapture
```

### Native GUI

Each command uses its own output directory. The first two attempts
found a narrow load worker stack, a closing dialog passing its press
to a counter and a compact roster hidden behind the panel control.
The native3 set passed all 13 cases. Native4 repeated the corrected
card and covered the older routes. The two rapid routes needed to close
the new chooser, then passed in native5.

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/pilot2.exe" -OutputDirectory "$root/native1" -Cases 'stable-v12-piacenza','stable-v12-review','stable-v12-loan','stable-v12-loan-single','stable-v12-transfer','stable-v12-vacant'
```

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/pilot3.exe" -OutputDirectory "$root/native2" -Cases 'stable-v12-loan','stable-v12-loan-single','stable-v12-broad','stable-v12-penetrate','stable-v12-piacenza','stable-v12-piacenza-compact','stable-v12-vacant-running','stable-v12-defended'
```

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/pilot4.exe" -OutputDirectory "$root/native3" -Cases 'stable-v12-piacenza-live-a','stable-v12-piacenza-live-b','stable-v12-piacenza-compact','stable-v12-review','stable-v12-piacenza','stable-v12-broad','stable-v12-penetrate','stable-v12-defended','stable-v12-vacant','stable-v12-vacant-running','stable-v12-loan','stable-v12-loan-single','stable-v12-transfer'
```

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/pilot5.exe" -OutputDirectory "$root/native4" -Cases 'stable-v12-piacenza','stable-v12-review','stable-v12-piacenza-compact','stable-ux-active-transfer','stable-border-a','stable-border-b','rapidA','rapidB','handoffA','stable-tactical-flow-a','stable-tactical-flow-b','stable-army-full-hq','participation-B'
```

```powershell
& ./tools/command_ux_native.ps1 -Binary "$root/pilot6.exe" -OutputDirectory "$root/native5" -Cases 'rapidA','rapidB'
```


```powershell
$env:ECH_FRONTLINE_PARTICIPATION_CAPTURE="$root/explicit-launch"
cargo run -p ech_app -- --scenario=free-play --faction=A
```

### Windows desktop

The GUI test instance ran without the framework pointer injector.
The document lists the window-relative inputs for the observed geometry.
Coordinates are specific to that window.

```powershell
$ErrorActionPreference='Stop'
if (Test-Path "$root/desktop") {throw 'Use a fresh location'}
New-Item -ItemType Directory -Path "$root/desktop" | Out-Null
Copy-Item -LiteralPath "$root/pilot4.exe" -Destination "$root/desktop/physical.exe"
$env:ECH_FRONTAGE_REVIEW='v12-piacenza'
$env:ECH_STRATEGIC_WIDTH='1280'
$env:ECH_SAVE_DIRECTORY="$root/desktop/saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/desktop/prefs"
while ((Get-Content "$root/native3/results.txt").Count -lt 13) {Start-Sleep -Seconds 1}
$proc=Start-Process -FilePath "$root/desktop/physical.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -PassThru -RedirectStandardOutput "$root/desktop/stdout.log" -RedirectStandardError "$root/desktop/stderr.log"
$proc.Id
if (!$proc.WaitForExit(480000)) {if (!$proc.HasExited) {$proc.Kill()};throw 'Desktop test timeout'}
$proc.ExitCode
```

A Windows input session found the single Project Echelon window belonging
to physical.exe. Right clicks at (987, 279), (1059, 278) and (913, 278)
produced reviews at (1, −1), a refusal at (1, −3), and a valid proposal
at (1, 1). Clicks at (89, 235), (1218, 77), (955, 77) and (945, 78)
approved, selected speed four, resumed and paused. The window was closed
after inspecting the blue counters. No unrelated window was targeted.

## Candidate profiles and paired analysis

The initial release test build found a helper gated to debug only.
The corrected build succeeded. The binary was rebuilt after the duty
label correction. Debug-only rapid probe changes are absent in release.
The workload commands were started after the other test jobs exited.

```powershell
$version='candidate'
$ErrorActionPreference='Stop'
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --example command_ux_sim_congestion --example intelligence_benchmark --example intelligence_baseline --example tactical_formation_profile --example piacenza_reserves --example tactical_point_sweep --lib --tests -p ech_app --bin ech_app --message-format=json > "$root/build-$version.jsonl"
if ($LASTEXITCODE -ne 0) {throw "Baseline build failed"}
$stages=Get-Content "$root/build-$version.jsonl" | Select-String -SimpleMatch '"name":"ech_sim"' | ForEach-Object { $_.Line | ConvertFrom-Json } | Where-Object { $_.target.name -eq 'ech_sim' -and $_.profile.test -and $_.executable } | Select-Object -First 1
if (!$stages) {throw "Missing exact simulation test path"}
$stages.executable
Copy-Item -LiteralPath $stages.executable -Destination "$root/$version-stages.exe"
$examples="$build/release/examples"
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/$version.exe"
Copy-Item -LiteralPath "$examples/formation_movement_benchmark.exe" -Destination "$root/$version-movement.exe"
```


```powershell
$ErrorActionPreference='Stop'
cargo build --offline --locked --release -p ech_app --bin ech_app
if ($LASTEXITCODE -ne 0) {throw 'final app build failed'}
Copy-Item -LiteralPath "$build/release/ech_app.exe" -Destination "$root/candidate.exe"
```


```powershell
$version='candidate'
$ErrorActionPreference='Stop'
$examples="$build/release/examples"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$root/tactical-$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet tactical -Repeats 2
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -StageExecutable "$root/$version-stages.exe" -OutputDirectory "$root/$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet all -Repeats 2
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$root/transfers-$version" -MapDirectory $env:ECH_V3_ASSET_DIR -RunSet transfers -Repeats 2
& ./tools/command_ux_render_profile.ps1 -Executable "$root/$version.exe" -OutputDirectory "$root/$version-render" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'battle','manual' -SampleTimeline
& "$examples/tactical_point_sweep.exe" > "$root/sweep-$version.csv"
if ($LASTEXITCODE -ne 0) {throw "Sweep failed"}
Copy-Item -LiteralPath "$root/candidate.exe" -Destination "$root/scale-candidate.exe"
$ErrorActionPreference='Stop'
foreach ($size in 1000,5000,10000,20000) {
 & ./tools/command_ux_render_profile.ps1 -Executable "$root/scale-$version.exe" -OutputDirectory "$root/physical-$version/$size" -MapDirectory $env:ECH_V3_ASSET_DIR -Cases 'manual' -SampleTimeline -PhysicalUnits $size
 if (!(Select-String -LiteralPath "$root/physical-$version/$size/manual/stderr.log" -SimpleMatch "native timing roster of $size physical units")) {throw "Wrong roster size $size"}
 $f = Get-ChildItem "$root/physical-$version/$size/manual" -Filter 'ech-*.csv' | Select-Object -First 1
 if (!$f -or (Import-Csv -LiteralPath $f.FullName).Count -ne 600) {throw "Scale capture $size incomplete"}
 Write-Output "Verified $size"
}
```


```powershell
$out="docs/evidence/tactical-formation-v12"
$deps="$build/release/deps"
$env:RUSTUP_TOOLCHAIN='1.98.0'
rustfmt --edition 2024 "$out/modes.rs"
rustfmt --edition 2024 --check "$out/modes.rs"
Remove-Item Env:RUSTUP_TOOLCHAIN
rustc --edition 2024 -C opt-level=3 -D warnings -L "dependency=$deps" --extern "ech_sim=$deps/libech_sim-4ee33425bf32ec5d.rlib" --extern "ech_core=$deps/libech_core-fa6224d2049cdcb0.rlib" "$out/modes.rs" -o "$root/modes.exe"
if ($LASTEXITCODE -ne 0) {throw 'modes build failed'}
& "$root/modes.exe" | Set-Content -LiteralPath "$out/modes.txt" -Encoding ASCII
if ($LASTEXITCODE -ne 0) {throw 'modes failed'}
```


```powershell
python -B tools/tactical_formation_compare.py "$root/tactical-base" "$root/tactical-candidate" "$root/tactical.json"
python -B tools/command_ux_sim_compare.py "$root/base" "$root/candidate" "$root/comparison.json"
python -B tools/analyse_command_ux_render_profile.py "$root/base-render" "$root/candidate-render"
python -B tools/tactical_v12_compare.py "$root" "docs/evidence/tactical-formation-v12/paired.json" --large-baseline "$root/physical-complete-base/20000"
```

For the compact evidence files the repeated memory blocks are checked
for equality then stored once. The tactical comparison is copied intact.

```python
from pathlib import Path
import json
root = Path('target/tfa12')
dst = Path('docs/evidence/tactical-formation-v12')
def read(file): return file.read_text(encoding='utf-8-sig')
import shutil
m=json.loads(read(root/'comparison.json'))
for k in ('intel','active','march'):
 assert m.pop('memory-'+k)==m['memory-congestion']
m['memory_all_workers']=m.pop('memory-congestion')
(dst/'regression.json').write_bytes((json.dumps(m,indent=2)+'\n').encode())
shutil.copyfile(root/'tactical.json',dst/'tactical.json')
```

### Branch checks

```powershell
git diff --check b26503b HEAD
git status --short --branch
git push -u origin Tactical-Formation-AI-V1.2
git ls-remote origin refs/heads/main refs/heads/Tactical-Formation-AI-V1.2
```
