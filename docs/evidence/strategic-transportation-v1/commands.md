# Project Echelon · Strategic Transportation V1 verification commands

Run from the repository root in PowerShell. The local package, historical
fixtures and warmed build directories below were already present on the
verification machine. Use a fresh output directory on a repeat. No campaign
save directory was shared with the player. The game binaries were run in
hidden native windows with scripted input and render readback.

## Starting point and environment

```powershell
git status --short --branch
git rev-parse HEAD
git ls-remote --heads origin main Strategic-Transportation-V1
git diff --exit-code e779fc1 20ab33c
git switch -c Strategic-Transportation-V1
foreach ($member in 'a','b','c','d') {
    git worktree add --detach "target/stv1/$member" e779fc1e01705cb951b206274674f7f5a7ca58be
}
$root = 'E:\Project-Echelon\target\stv1'
$build = "$env:TEMP\Project-Echelon-build\4d9d9284590d"
$release = 'E:\Project-Echelon\target\pca\profile-build'
$env:RUSTUP_TOOLCHAIN='1.98.0'
$env:CARGO_BUILD_JOBS='6'
$env:CARGO_NET_OFFLINE='true'
$env:BEVY_ASSET_ROOT='E:\Project-Echelon'
$env:ECH_SAVE_DIRECTORY="$root\isolated\saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root\isolated\prefs"
$env:ECH_V3_ASSET_DIR="E:\Project-Echelon\map-generation\output\northern-italy-v3"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root\isolated"
$env:ECH_V31_LEGACY_CHECKPOINTS="E:\Project-Echelon\target\tfa11\legacy"
$env:ECH_V1_OPPONENT_SAMPLE="$env:TEMP\ech-cux1-79647c9\pre-v1-saves\Opponent B 15024.echsave"
$env:ECH_TACTICAL_LEGACY="E:\Project-Echelon\target\tfa11\active-legacy"
$env:ECH_TACTICAL_V11_LEGACY="E:\Project-Echelon\target\tfa11\policy2"
$env:ECH_TACTICAL_V12_LEGACY="E:\Project-Echelon\target\tfa12\policy3"
$env:ECH_TACTICAL_V11_DRAWING_OUTPUT="$root/drawing-final.csv"
```

The four detached worktrees were for non-overlapping edits. The lead copied
reviewed files by path and ran builds from the branch checkout. No other
branch received a commit. Logs and temporary command output went under
`target/stv1`. The following commands show the test arguments without
per-log redirections. Focused filters overlap with the workspace suite.

## Pre-change input checks

```powershell
cargo test -p ech_app --bin ech_app windows_coalesced -- --nocapture
if($LASTEXITCODE) {exit 1}
cargo test -p ech_app --bin ech_app help_ -- --nocapture
if($LASTEXITCODE) {exit 1}
cargo test -p ech_app --bin ech_app overview_wheel -- --nocapture
if($LASTEXITCODE) {exit 1}
cargo test -p ech_app --bin ech_app stack_face -- --nocapture
if($LASTEXITCODE) {exit 1}
cargo test -p ech_app --bin ech_app guided_row_and_parent -- --nocapture
Copy-Item -LiteralPath target/psv2/play4.exe -Destination "$root/baseline.exe"
Copy-Item -LiteralPath target/psv2/opt3.exe -Destination "$root/v2.exe"
```

These binaries came from the identical Presentation V2 tree, verified by
tree comparison. The old release SHA-256 was
`3B6EFE93FDFA52FE7ECED176DAE4B429F540FF0DA7EA1B0DFB6FAF1A760EF629`.
For a clean reproduction build the baseline first on e779fc1 with the
same debug and release commands below and use the corresponding names.

## Build and verification

```powershell
cargo fmt --all
cargo build --locked --offline -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/play3.exe"
cargo build --release --locked --offline -p ech_sim --example rail_benchmark --target-dir "$release"
Copy-Item -LiteralPath "$release/release/examples/rail_benchmark.exe" -Destination "$root/bench1.exe"
cargo build --release --locked --offline -p ech_app --target-dir "$release"
Copy-Item -LiteralPath "$release/release/ech_app.exe" -Destination "$root/opt1.exe"
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_sim --lib rail -- --include-ignored --nocapture
cargo test -p ech_sim --test rail_process -- --include-ignored --skip _worker --nocapture
cargo test -p ech_app --bin ech_app rail -- --include-ignored --nocapture
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app windows_coalesced -- --nocapture
cargo test -p ech_app --bin ech_app guided -- --include-ignored
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker
cargo run -p ech_mapgen
cargo test -p ech_sim --lib player_order_ -- --include-ignored --nocapture
cargo test -p ech_sim --test tactical_advance_authority -- --ignored --nocapture --test-threads=1 --skip _worker
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle
python -B -m unittest discover -s tools -p test_analyse_rail.py -v
python -B -m unittest discover -s tools -p test_analyse_scalability.py -v
git diff --check
```

Earlier integration runs also used `cargo check -p ech_sim --all-targets`,
`cargo test -p ech_sim --test rail_process -- --nocapture` and the corresponding
debug and release commands above. The first check exposed a borrow overlap
in the assembly handler. The first workspace check also caught two benchmark
fixture errors and an incomplete receipt match. The first opt-in app run
had one failure because the two lessons leaked into a historical 54-row
reference. The historical list now excludes the new keys. The assertion
is unchanged. The opt-in suite and the full verification commands were
rerun. Child workers are invoked by their parent tests. Historical capture
generation is excluded to preserve the reference fixtures. The release
non-app run excludes measurement filters. Its results are separate from
the two dedicated profiling scripts.

## Scripted native acceptance

The original invocations used the following loop with literal case lists.
Use separate shells for native probes and performance measurements.

```powershell
function Invoke-EchelonNativeCases([string]$Bin,[string]$Prefix,[string[]]$Cases) {

$env:ECH_HELP_AUDIT='1'

foreach ($case in $Cases) {
    $name="${Prefix}-$case"
    $args2=@('--scenario=free-play','--faction=A')
    $env:ECH_GUIDED_CAPTURE=$null
    $env:ECH_GUIDED_LESSON=$null
    $env:ECH_ZOOM_CAPTURE=$null
    $env:ECH_FORMATION_MARCH_CAPTURE=$null
    $env:ECH_AUTHORITY_GATE=$null
    $env:ECH_OVERVIEW_CAPTURE=$null
    if ($case -eq 'italy') {
      $env:ECH_OVERVIEW_CAPTURE='1'
      $env:ECH_OVERVIEW_CAPTURE_DIR="$root/$name"
      $args2=@('--scenario=italy')
    } elseif ($case -like 'wheel*') {
       $env:ECH_ZOOM_CAPTURE="$root/$name"
       if ($case -eq 'wheelB') { $args2[1]='--faction=B' }
    } elseif ($case -like 'guide*') {
       $env:ECH_GUIDED_CAPTURE="$root/$name"
       $env:ECH_GUIDED_LESSON=$case.Substring(6)
       $args2=@()
    } else {
       $env:ECH_AUTHORITY_GATE=$case.Substring(2)
       $env:ECH_FORMATION_MARCH_CAPTURE="$root/$name"
       New-Item -ItemType Directory -Force -Path "$root/$name" | Out-Null
       $args2[1]="--faction="+$case.Substring(0,1)
    }
    $parameters=@{FilePath="$root/${Bin}.exe";WindowStyle="Hidden";RedirectStandardOutput="$root/$name.out";RedirectStandardError="$root/$name.log";PassThru=$true}
    if ($args2.Length) { $parameters.ArgumentList=$args2 }
    $p=Start-Process @parameters
    if (!$p.WaitForExit(135000)) { throw "Trial $name still running after 135s" }
    $p.WaitForExit()
    "$name exited $($p.ExitCode)"
    Get-Content "$root/$name.log" | Select-Object -Last 4
}
}
$smoke = @('wheelA','wheelB','guide-v12-loan','A-assigned','B-stacked','guide-march-direct')
Invoke-EchelonNativeCases 'baseline' 'base' $smoke
Invoke-EchelonNativeCases 'play3' 'post' ($smoke + 'italy')
Invoke-EchelonNativeCases 'opt1' 'final' @('guide-rail-division','guide-rail-stop')
```

The first two debug iterations used the same build command with copies
called `play1` and `play2`. The first ran `guide-rail-division`, the second
ran both rail lessons. The final images were encoded directly from the
release P6 captures. The conversion helper is included in the raw archive.

```powershell
$evidence = "docs/evidence/strategic-transportation-v1"
New-Item -Force -ItemType Directory -Path $evidence | Out-Null
node "$root/encode.cjs" "$root/final-guide-rail-stop/02-rail-station.ppm" "$evidence/station.png"
node "$root/encode.cjs" "$root/final-guide-rail-division/03-rail-admission.ppm" "$evidence/admission.png"
node "$root/encode.cjs" "$root/final-guide-rail-division/05-rail-transit.ppm" "$evidence/transit.png"
node "$root/encode.cjs" "$root/final-guide-rail-division/06-rail-arrival.ppm" "$evidence/arrival.png"
node "$root/encode.cjs" "$root/final-guide-rail-stop/04-rail-stopped.ppm" "$evidence/stopped.png"
```

## Timed measurements

Early investigations used `& "$release/release/examples/rail_benchmark.exe" 1000 interrupted`
and the same command with `20000 interrupted`. They ran during development,
outside the quiet repeats. The early JSON records in the archive retain
concurrent build effects. They demonstrate work counts and scheduling
changes. The final comparison uses the commands below. The old first
presentation pass preceded implementation. The remaining runs started
after the compilers and game sessions exited.

```powershell
foreach ($n in 1000,5000,10000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/v2.exe" -OutputDirectory "$root/before1-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/before1" --counts $n > "$root/before1-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated before1 $n"
}
while (Get-Process -Name cargo,rustc,ech_app,play3,opt1 -ErrorAction SilentlyContinue) {Start-Sleep -Seconds 5}
Start-Sleep -Seconds 2
& .\tools\rail_profile.ps1 -Benchmark "$root/bench1.exe" -Executable "$root/opt1.exe" -OutputDirectory "$root/probe" -Counts 1000
if (!$?) {exit 1}
python -B tools/analyse_rail.py "$root/probe" --counts 1000 | Set-Content -Encoding ascii "$root/probe.jsonl"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
'Rail validation passed'
& .\tools\rail_profile.ps1 -Benchmark "$root/bench1.exe" -Executable "$root/opt1.exe" -OutputDirectory "$root/rail1"
if (!$?) {exit 1}
& .\tools\rail_profile.ps1 -Benchmark "$root/bench1.exe" -Executable "$root/opt1.exe" -OutputDirectory "$root/rail2" -Reverse
if (!$?) {exit 1}
python -B tools/analyse_rail.py "$root/rail1" "$root/rail2" | Set-Content -Encoding ascii "$root/rail.jsonl"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
foreach ($n in 1000,5000,10000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt1.exe" -OutputDirectory "$root/after1-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/after1" --counts $n > "$root/after1-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated after1 $n"
}
foreach ($n in 20000,10000,5000,1000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/v2.exe" -OutputDirectory "$root/before2-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/before2" --counts $n > "$root/before2-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated before2 $n"
}
foreach ($n in 20000,10000,5000,1000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt1.exe" -OutputDirectory "$root/after2-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/after2" --counts $n > "$root/after2-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated after2 $n"
}
python -B tools/analyse_scalability.py "$root/before1" "$root/after1" --repeat "$root/before2" "$root/after2" | Set-Content -Encoding ascii "$root/paired.jsonl"
if ($LASTEXITCODE) { exit $LASTEXITCODE }
```

The first two pairs had a wide spread at 1k and a difference in tactical
FPS at 20k. These additional runs repeated both endpoints twice. The
archive includes both analyses. Tables use all four pairs at those sizes.

```powershell
while (Get-Process -Name cargo,rustc,ech_app,play3,opt1 -ErrorAction SilentlyContinue) {Start-Sleep -Seconds 5}
Start-Sleep -Seconds 2
foreach ($n in 1000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt1.exe" -OutputDirectory "$root/after3-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/after3" --counts $n > "$root/after3-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated after3 $n"
}
foreach ($n in 1000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/v2.exe" -OutputDirectory "$root/before3-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/before3" --counts $n > "$root/before3-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated before3 $n"
}
foreach ($n in 20000,1000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/v2.exe" -OutputDirectory "$root/before4-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/before4" --counts $n > "$root/before4-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated before4 $n"
}
foreach ($n in 20000,1000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt1.exe" -OutputDirectory "$root/after4-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/after4" --counts $n > "$root/after4-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated after4 $n"
}
python -B tools/analyse_scalability.py "$root/before1" "$root/after1" --repeat "$root/before2" "$root/after2" --repeat "$root/before3" "$root/after3" --repeat "$root/before4" "$root/after4" --counts 1000 20000 | Set-Content -Encoding ascii "$root/extra.jsonl"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
python -B "$root/record.py"
python -B "$root/pack.py"
```

The first 1k and 20k exploratory binaries preceded the scheduling change.
The replay test was then strengthened to mix engaged members into both
selections and to check the envelope and Free Play binding. Only the test
harness changed after the release capture builds. Formatting, checking,
Clippy, the rail process suite, workspace tests and release opt-ins passed
again. The packaging scripts in the archive consume the original logs and
summaries. The two analysis tools need only the archived raw runs.

To check the archive, I extracted it under `target/stv1/validate` and
compared the three regenerated outputs to the copies in the archive.
The analysis programs use only the Python standard library. The last
command shows the slowest frame in the 20k movement runs using the
original local capture paths.

```powershell
python -B -m zipfile -e docs/evidence/strategic-transportation-v1/profiles.zip "$root/validate"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
python -B tools/analyse_rail.py "$root/validate/rail1" "$root/validate/rail2" | Set-Content -Encoding ascii "$root/checkrail.jsonl"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
python -B tools/analyse_scalability.py "$root/validate/before1" "$root/validate/after1" --repeat "$root/validate/before2" "$root/validate/after2" | Set-Content -Encoding ascii "$root/checkpaired.jsonl"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
python -B tools/analyse_scalability.py "$root/validate/before1" "$root/validate/after1" --repeat "$root/validate/before2" "$root/validate/after2" --repeat "$root/validate/before3" "$root/validate/after3" --repeat "$root/validate/before4" "$root/validate/after4" --counts 1000 20000 | Set-Content -Encoding ascii "$root/checkextra.jsonl"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
foreach ($kind in 'rail','paired','extra') {
    if ((Get-FileHash "$root/check$kind.jsonl").Hash -ne (Get-FileHash "$root/validate/$kind.jsonl").Hash) {throw "Mismatch in $kind"}
    Write-Output "$kind reproduced"
}
python -B "$root/hot.py"
```

## Branch publication

Git flagged a blank line at the end of the Python test before the third
commit. I removed it and reran both Python suites. The commands below
include the successful staging and verification steps.

```powershell
if ((git branch --show-current) -ne 'Strategic-Transportation-V1') {throw "Unexpected branch"}
if ((git rev-parse HEAD) -ne 'e779fc1e01705cb951b206274674f7f5a7ca58be') {throw "Unexpected branch base"}
git add -- assets/scenarios/italy-rail-v1.json crates/ech_sim/src crates/ech_app/src/clock.rs crates/ech_app/src/clock/receipts.rs crates/ech_app/src/simulation.rs crates/ech_app/src/session.rs docs/railway-fixture-v1.md
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git diff --cached --check
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git commit -m "Dispatch capacity-limited railway batches through country orders and save V16"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git add -- crates/ech_app/src/guided.rs crates/ech_app/src/macro_units.rs crates/ech_app/src/main.rs crates/ech_app/src/rail_ui.rs crates/ech_app/src/rail_ui crates/ech_app/src/scenario_browser_tests.rs crates/ech_app/src/scenario_catalogue/reviews.rs crates/ech_app/src/selection.rs crates/ech_app/src/toolbar.rs crates/ech_app/src/toolbar/room.rs crates/ech_app/src/toolbar_icons.rs crates/ech_app/src/units.rs
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git diff --cached --check
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git commit -m "Show rail routes, capacity and passenger progress with two guided lessons"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
$file = (Resolve-Path -LiteralPath tools/test_analyse_rail.py).Path
[System.IO.File]::WriteAllText($file, [System.IO.File]::ReadAllText($file).TrimEnd() + "`n")
python -B -m unittest discover -s tools -p test_analyse_rail.py -v
if ($LASTEXITCODE) {exit $LASTEXITCODE}
python -B -m unittest discover -s tools -p test_analyse_scalability.py -v
if ($LASTEXITCODE) {exit $LASTEXITCODE}
if ((git branch --show-current) -ne 'Strategic-Transportation-V1') {throw "Unexpected branch"}
git add -- crates/ech_app/src/timing_capture.rs crates/ech_app/src/timing_capture/scale.rs crates/ech_app/src/timing_capture/rail.rs crates/ech_sim/examples/rail_benchmark.rs crates/ech_sim/examples/support/rail_fixture.rs crates/ech_sim/tests/rail_process.rs tools/analyse_rail.py tools/rail_profile.ps1 tools/test_analyse_rail.py
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git diff --cached --check
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git commit -m "Verify interrupted rail replay and measure congestion through 20k units"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git status --short --branch
$manifest = 'docs/evidence/strategic-transportation-v1/files.txt'
$paths = @(git diff --name-only e779fc1 HEAD) + @(git diff --name-only) + @(git ls-files --others --exclude-standard) + @($manifest)
$paths | Sort-Object -Unique | Set-Content -Encoding ascii -LiteralPath $manifest
(Get-Content -LiteralPath $manifest).Count
if ((git branch --show-current) -ne 'Strategic-Transportation-V1') {throw "Unexpected branch"}
git add -- README.md docs/architecture.md docs/save-load-v1.md docs/strategic-transportation-v1.md docs/strategic-transportation-v1-verification.md docs/evidence/strategic-transportation-v1
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git diff --cached --check
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git commit -m "Document strategic rail controls, compatibility and paired Windows results"
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git diff --check e779fc1 HEAD
git status --short --branch
git log --oneline -4
if ((git branch --show-current) -ne 'Strategic-Transportation-V1') {throw "Unexpected branch"}
if ((git rev-parse main) -ne 'e779fc1e01705cb951b206274674f7f5a7ca58be') {throw 'Unexpected main'}
if (Compare-Object (Get-Content -LiteralPath docs/evidence/strategic-transportation-v1/files.txt) @(git diff --name-only e779fc1 HEAD)) {throw "File list mismatch"}
if (git status --porcelain) {throw "Working tree is dirty"}
git diff --check e779fc1 HEAD
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git diff --stat e779fc1 HEAD | Select-Object -Last 1
git rev-parse HEAD
git push -u origin Strategic-Transportation-V1
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git ls-remote --heads origin main Strategic-Transportation-V1
if ($LASTEXITCODE) {exit $LASTEXITCODE}
git rev-parse HEAD
git status --short --branch
```
