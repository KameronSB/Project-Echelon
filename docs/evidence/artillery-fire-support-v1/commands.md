# Project Echelon · Artillery and Fire Support V1 commands

Windows PowerShell, from the project root. Each test shell inherited the following environment. Paths identify this installation. Keep the V3 and legacy fixture locations read-only and use a fresh output root for another run.

```powershell
$root='E:\Project-Echelon\target\afs1'
$build="$env:TEMP\Project-Echelon-build\4d9d9284590d"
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

## Source and baseline

The merged roles tip and main had the same tree. The release executable and two example binaries matched the retained roles delivery byte for byte. These baseline copies preceded development. The first profile launch stopped on two idle Cargo launchers for an already running game. The measured runs below left that existing game open and exempted those two PID values only. Check current process identities before repeating. The replay executable initially had an incorrect filename in the launcher. The corrected command is shown below.

```powershell
git status --short --branch
git ls-remote origin refs/heads/main refs/heads/Specialised-Battalion-Roles-V1 refs/heads/Artillery-Fire-Support-V1
git switch -c Artillery-Fire-Support-V1 52ee427fb32ed25157adfa9f4b578b885ea95b5c
foreach ($item in 'app','move','replay') {
 $source=switch($item) {'app' {"$release/release/ech_app.exe"} 'move' {"$release/release/examples/formation_movement_benchmark.exe"} 'replay' {"$release/release/examples/v3_playable_benchmark.exe"}}
 if((Get-FileHash $source).Hash -ne (Get-FileHash "target/sbr1/candidate-$item.exe").Hash) {throw "baseline changed $item"}
 Copy-Item -LiteralPath $source -Destination "$root/base-$item.exe"
}
Copy-Item "$build/debug/ech_app.exe" "$root/base-debug.exe"
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,base-debug,play,game,gate -ErrorAction SilentlyContinue | Where-Object Id -notin 27968,33220) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(27968,33220)
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}
$env:ECH_SCALE_ROLES='1'
$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial base-app mainmix @(20000,1000,5000,10000)
$env:ECH_SCALE_ROLES=$null
$env:ECH_SCALE_REDEPLOY=$null
Invoke-ScaleTrial base-app mainfoot @(20000,1000,5000,10000)
& ./tools/formation_movement_profile.ps1 -Executable "$root/base-move.exe" -OutputDirectory "$root/main" -Divisions @(2000) -Strategic mixed -Roles -Repeats 2
if (!$?) {exit 1}
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/original.echsave" "--output=$root/original-100.json"
if ($LASTEXITCODE) {exit 1}
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/original-replay"
```

## Builds and tests

Formatting ran against a detached checkout of the verified code so the user's existing whitespace edit in presentation_probe.rs remained untouched. The other commands ran on the integration checkout. The live branch and detached tree had identical tracked code apart from that edit. A nonzero exit aborts the relevant block.

```powershell
git worktree add --detach "$root/verified" HEAD
Set-Location "$root/verified"
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
```

```powershell
cargo check --workspace --all-targets *> "$root/check.log"
if ($LASTEXITCODE) {Get-Content "$root/check.log" -Tail 60;exit 1}
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy.log"
if ($LASTEXITCODE) {Get-Content "$root/clippy.log" -Tail 80; exit 1}
cargo test --workspace --all-targets *> "$root/workspace.log"
if ($LASTEXITCODE) {Get-Content "$root/workspace.log" -Tail 60 | Select-Object -Last 20 | ForEach-Object {$_.Substring(0,[Math]::Min(190,$_.Length))}; exit 1}
cargo test -p ech_app macro -- --nocapture *> "$root/macro.log"
if ($LASTEXITCODE) {Get-Content "$root/macro.log" -Tail 30 | Select-Object -Last 20 | ForEach-Object {$_.Substring(0,[Math]::Min(190,$_.Length))}; exit 1}
cargo test -p ech_app overview -- --nocapture *> "$root/overview.log"
if ($LASTEXITCODE) {Get-Content "$root/overview.log" -Tail 30 | Select-Object -Last 20 | ForEach-Object {$_.Substring(0,[Math]::Min(190,$_.Length))}; exit 1}
cargo test -p ech_app --bin ech_app -- --include-ignored redeploy guided_ *> "$root/guided-final.log"
if ($LASTEXITCODE) {Get-Content "$root/guided-final.log" -Tail 32 | Select-Object -Last 20 | ForEach-Object {$_.Substring(0,[Math]::Min(190,$_.Length))};exit 1}
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker *> "$root/app-opt.log"
if ($LASTEXITCODE) {Get-Content "$root/app-opt.log" -Tail 42 | Select-Object -Last 20 | ForEach-Object {$_.Substring(0,[Math]::Min(190,$_.Length))};exit 1}
cargo run -p ech_mapgen *> "$root/mapgen.log"
Get-Content "$root/mapgen.log" -Tail 6 | Select-Object -Last 20 | ForEach-Object {$_.Substring(0,[Math]::Min(190,$_.Length))};exit $LASTEXITCODE
```

```powershell
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/v18-opt.log"
if ($LASTEXITCODE) {Get-Content "$root/v18-opt.log" -Tail 15|ForEach-Object {$_.Substring(0,[Math]::Min(200,$_.Length))};exit 1}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/v18-transport.log"
if ($LASTEXITCODE) {Get-Content "$root/v18-transport.log" -Tail 15|ForEach-Object {$_.Substring(0,[Math]::Min(200,$_.Length))};exit 1}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/v18-corridor.log"
Get-Content "$root/v18-corridor.log" -Tail 20;exit $LASTEXITCODE
```

```powershell
cargo build --locked --offline -p ech_app *> "$root/final-build.log"
if ($LASTEXITCODE) {Get-Content "$root/final-build.log" -Tail 66;exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/debug-client.exe"
Get-Content "$root/final-build.log" -Tail 5
```

```powershell
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/candidate-release.log"
if ($LASTEXITCODE -ne 0) {Get-Content "$root/candidate-release.log" -Tail 35;exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/candidate-app.exe"
Get-Content "$root/candidate-release.log" -Tail 3
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release
if ($LASTEXITCODE -ne 0) { exit 1 }
Copy-Item "$release/release/examples/formation_movement_benchmark.exe" "$root/candidate-move.exe"
Copy-Item "$release/release/examples/v3_playable_benchmark.exe" "$root/candidate-replay.exe"
```

```powershell
& "$root/candidate-replay.exe" --ticks=600 --repeats=2 "--output=$root/candidate-replay"
if ($LASTEXITCODE) {exit 1}
foreach ($case in 'uncommanded','hold','capture-and-hold') {
$ref=(Get-FileHash "$root/original-replay/$case-authority-digests.json").Hash
$new=(Get-FileHash "$root/candidate-replay/$case-authority-digests.json").Hash
if ($ref -ne $new) {throw "Replay mismatch $case"}
"$case matched $ref"
}
& "$root/candidate-move.exe" --player --divisions=100 --repeats=1 "--read-checkpoint=$root/original.echsave" "--output=$root/legacy.json"
```

## Native play and desktop attempt

The first trial build used the debug executable. The release client repeated all ten exercises and ran earlier guides. The separate authority probes require debug assertions. Each file exercise uses a new save directory. A PASS line and a rendered result are required for each guide.

```powershell
cargo build --locked --offline -p ech_app *> "$root/dev.log"
if ($LASTEXITCODE) {Get-Content "$root/dev.log" -Tail 66;exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/checked.exe"
Get-Content "$root/dev.log" -Tail 5
function Invoke-PresentationTrials($binary, $prefix, $cases) {
    $env:ECH_HELP_AUDIT='1'

    foreach ($case in $cases) {
        $name="$prefix-$case"
        $env:ECH_SAVE_DIRECTORY="$root/isolated/$name-saves"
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
        $parameters=@{FilePath="$root/${binary}.exe";WindowStyle="Hidden";RedirectStandardOutput="$root/$name.out";RedirectStandardError="$root/$name.log";PassThru=$true}
        if ($args2.Length) { $parameters.ArgumentList=$args2 }
        $p=Start-Process @parameters
        if (!$p.WaitForExit(135000)) { throw "Trial $name still running after 135s" }
        $p.WaitForExit()
        "$name exited $($p.ExitCode)"
        Get-Content "$root/$name.log" | Select-Object -Last 4
    }
}
Invoke-PresentationTrials 'checked' 'early' @('guide-fire-organisation','guide-fire-compare','guide-fire-heavy','guide-fire-ai','guide-fire-reload','guide-fire-classes','guide-fire-ammo')
Invoke-PresentationTrials 'candidate-app' 'native' @('guide-fire-reserve','guide-fire-organisation','guide-fire-compare','guide-fire-classes','guide-fire-range','guide-fire-regiment','guide-fire-ammo','guide-fire-heavy','guide-fire-ai','guide-fire-reload','guide-roles-division','guide-roles-loan','guide-roles-transfer','guide-roles-transport','guide-roles-mobility','guide-roles-terrain','guide-roles-recon','guide-roles-armour','guide-redeploy-compare','guide-redeploy-division','guide-redeploy-army','guide-redeploy-front','guide-redeploy-redirect','guide-redeploy-recover','guide-redeploy-interrupt','guide-redeploy-group','guide-v12-loan','guide-march-direct','guide-v12-defended')
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/authority-prefs"
Invoke-PresentationTrials 'debug-client' 'gates' @('A-assigned','B-assigned','A-unassigned','B-unassigned','A-stacked','B-stacked','A-selection','B-selection','A-redeploy','B-redeploy','wheelA','wheelB','italy')
```

```powershell
$env:ECH_AUTHORITY_PASSIVE='1'
$env:ECH_AUTHORITY_GATE='redeploy'
$env:ECH_FORMATION_MARCH_CAPTURE="$root/desktop"
New-Item -ItemType Directory -Path "$root/desktop" -Force|Out-Null
Copy-Item -LiteralPath "$root/checked.exe" -Destination "$root/desktop-game.exe"
$p=Start-Process -FilePath "$root/desktop-game.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -RedirectStandardError "$root/desktop.log" -RedirectStandardOutput "$root/desktop.out" -PassThru
$p.Id
Start-Sleep -Seconds 5
Get-Content "$root/desktop.log" -Tail 4|ForEach-Object {$_.Substring(0,[Math]::Min(200,$_.Length))}
```

Windows Computer Use used list_apps, get_window, activate_window, get_window_state, one screenshot-bound click at (834,395), and an immediate refresh. The passive game logged the expected U1090 selection. The refreshed image showed a different window, so no further desktop input was sent. Only the new test process was ended after checking its path.

The ten full frames were encoded as PNG without changing dimensions or content.

```powershell
Add-Type -AssemblyName PresentationCore
function Convert-RenderCapture([string]$Source,[string]$Destination){
    $buffer = [IO.File]::ReadAllBytes($Source)
    $header = [Text.Encoding]::ASCII.GetString($buffer,0,32)
    if ($header -notmatch "^P6\n(\d+) (\d+)\n255\n") { throw "Unknown capture header" }
    $width = [int]$Matches[1]
    $height = [int]$Matches[2]
    $stride = 3*$width
    $raw = [byte[]]::new($height*$stride)
    if ($raw.Length + $Matches[0].Length -ne $buffer.Length) {throw "Truncated frame"}
    [Buffer]::BlockCopy($buffer,$Matches[0].Length,$raw,0,$raw.Length)
    $bitmap = [Windows.Media.Imaging.BitmapSource]::Create($width,$height,96,96,[Windows.Media.PixelFormats]::Rgb24,$null,$raw,$stride)
    $encoder = New-Object Windows.Media.Imaging.PngBitmapEncoder
    $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = [IO.File]::Create($Destination)
    try { $encoder.Save($stream) } finally { $stream.Dispose() }
}
Convert-RenderCapture "$root/native-guide-fire-organisation/stage-1.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/organisation.png"
Convert-RenderCapture "$root/native-guide-fire-compare/stage-2.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/compare.png"
Convert-RenderCapture "$root/native-guide-fire-classes/stage-4.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/classes.png"
Convert-RenderCapture "$root/native-guide-fire-range/stage-2.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/range.png"
Convert-RenderCapture "$root/native-guide-fire-regiment/stage-2.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/regiment.png"
Convert-RenderCapture "$root/native-guide-fire-reserve/action-1-3.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/reserve.png"
Convert-RenderCapture "$root/native-guide-fire-ammo/stage-1.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/ammo.png"
Convert-RenderCapture "$root/native-guide-fire-heavy/stage-5.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/heavy.png"
Convert-RenderCapture "$root/native-guide-fire-ai/stage-0.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/ai.png"
Convert-RenderCapture "$root/native-guide-fire-reload/loaded.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/reload.png"
```

## Native scale

Run separately from functional probes. The 900-frame worker and the analyser measure existing simulation and presentation paths. The helper waits for competing builds and scripted clients to exit. The same two already idle launchers are exempt as in the baseline.

```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(24)
    while ((Get-Process cargo,rustc,candidate-app,debug-client,candidate-move,candidate-replay -ErrorAction SilentlyContinue | Where-Object Id -notin 27968,33220) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(27968,33220)
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}
$env:ECH_SCALE_REDEPLOY='1'
$env:ECH_SCALE_ARTILLERY='1'
Invoke-ScaleTrial candidate-app guns @(1000,5000,10000,20000)
$env:ECH_SCALE_ARTILLERY=$null
$env:ECH_SCALE_ROLES='1'
Invoke-ScaleTrial candidate-app mix @(20000,1000,5000,10000)
$env:ECH_SCALE_ROLES=$null
$env:ECH_SCALE_REDEPLOY=$null
Invoke-ScaleTrial candidate-app foot @(20000,1000,5000,10000)
```

## Focused and independent checks

The following commands include intermediate runs in the separate worktrees. The [headless report](headless.md) lists specialist B’s commands, the 16 workload runs and replay. The combined integration suite above includes the final code.

```powershell
cargo fmt -p ech_sim
cargo test -p ech_sim --lib artillery_roster -- --ignored --nocapture
cargo test -p ech_sim --lib -- artillery fire_support battalion::tests --nocapture
cargo +1.98.0 test --offline -j2 --target-dir E:/Project-Echelon/target/afs1/abuild -p ech_sim --test artillery_fire_support -- --nocapture
cargo +1.98.0 test --offline -j2 --target-dir E:/Project-Echelon/target/afs1/abuild -p ech_sim --lib -- artillery battalion::tests --test-threads=2
cargo +1.98.0 clippy --offline -j2 --target-dir E:/Project-Echelon/target/afs1/abuild -p ech_sim --lib --tests -- -D warnings
rustfmt +1.98.0 --edition 2024 --check crates/ech_sim/tests/artillery_fire_support.rs
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/afs1/cbuild -p ech_sim --lib fire_support::tests -- --include-ignored --nocapture
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/afs1/cbuild -p ech_sim --lib -- fire_support::tests state::opponent:: state::strength:: state::battle_groups:: --include-ignored --test-threads=2
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/afs1/cbuild -p ech_sim --lib fire_review -- --include-ignored --nocapture
cargo +1.98.0 fmt --all -- --check
git diff --cached --check
```

Specialist D ran the following from `E:/Project-Echelon/target/afs1/d`. The intermediate UI check denied Clippy lints. The fully integrated workspace check above also denied Rust warnings.

```powershell
cargo +1.98.0 fmt -p ech_app
cargo +1.98.0 fmt --all -- --check
cargo +1.98.0 check --offline -j3 -p ech_app --all-targets --target-dir E:/Project-Echelon/target/afs1/dbuild
cargo +1.98.0 clippy --offline -j3 -p ech_app --all-targets --no-deps --target-dir E:/Project-Echelon/target/afs1/dbuild -- -D clippy::all
```

## Integrated rechecks

The initial catalogue opt-in found a stale opponent-version expectation. The verified run below checks V3.1 and roster isolation in all 101 openings. The first release comparison exercise ended before its final observation. Fresh release and debug runs both passed. The controls for a Side A stacked HQ and a Side B selection drag needed corrected probe sites. Repeating the Side A probe in the previous client produced the same missing stack. The revised debug-only probe checks both sides without moving units or altering the scenario.

```powershell
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker *> "$root/app-verified.log"
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app --bin ech_app -- --include-ignored redeploy guided_
cargo run -p ech_mapgen
```

The following invocations reuse the presentation helper above. The checked-out code at `cd863ad` differs from the profiled release code only in tests, documentation and a debug-only probe.

```powershell
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/recheck-prefs"
Invoke-PresentationTrials 'candidate-app' 'recheck' @('guide-redeploy-compare')
Invoke-PresentationTrials 'debug-client' 'recheck-debug' @('guide-redeploy-compare')
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/control-prefs"
Invoke-PresentationTrials 'base-debug' 'control' @('A-stacked')
```

```powershell
cargo build --locked --offline -p ech_app *> "$root/probes-build.log"
if ($LASTEXITCODE) {Get-Content "$root/probes-build.log" -Tail 66;exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/probes.exe"
Get-Content "$root/probes-build.log" -Tail 5
Invoke-PresentationTrials 'probes' 'mirror' @('A-stacked','B-selection','B-stacked','A-selection')
git -C "$root/verified" switch --detach cd863ad
Set-Location "$root/verified"
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}

```

The final release simulation repeated the full headless matrix. Compare each JSON file’s `final_digest`, `outcome`, `artillery`, `units` and `map_cells` with the record of the same name in [headless.json](headless.json).

```powershell
$confirmed="$root/confirmed"
New-Item -ItemType Directory -Path $confirmed -Force|Out-Null
foreach ($case in 'combat','mixed','mass','loans') {
 foreach ($size in 100,500,1000,2000) {
  $name="artillery-$case-$size-divisions.json"
  & "$root/candidate-move.exe" "--strategic=$case" --artillery "--divisions=$size" --ticks=280 --repeats=1 "--output=$confirmed/$name" *> "$confirmed/$name.log"
  if($LASTEXITCODE){ Get-Content "$confirmed/$name.log" -Tail 4;exit 1 }
  "$case $size"
 }
}
```

The pre-existing application had exited by the time of the final rendering runs. To keep both builds under the same conditions the original executable ran again without a competing game. These repetitions supply the baseline for [native.json](native.json).

```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,probes,candidate-app,candidate-move,debug-client -ErrorAction SilentlyContinue | Where-Object Id -notin 27968,33220) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(27968,33220)
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}
$env:ECH_SCALE_ROLES='1'
$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial base-app pairedmix @(20000,1000,5000,10000)
$env:ECH_SCALE_ROLES=$null
$env:ECH_SCALE_REDEPLOY=$null
Invoke-ScaleTrial base-app pairedfoot @(20000,1000,5000,10000)
```

The analyser rejected the first 5,000-unit paired mixed baseline. Its wheel script stayed at 0.4. The shell exited before running the remaining trials. The same function ran again in a fresh shell with these arguments. The separate illustration run produced eight proof frames. Only its regional frame is included here. The analyser excludes screenshot runs from timing comparisons.

```powershell
$env:ECH_SCALE_ROLES='1'
$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial base-app pairedmix2 @(5000,10000)
$env:ECH_SCALE_ROLES=$null
$env:ECH_SCALE_REDEPLOY=$null
Invoke-ScaleTrial base-app pairedfoot @(20000,1000,5000,10000)
$env:ECH_SCALE_REDEPLOY='1'
$env:ECH_SCALE_ARTILLERY='1'
& .\tools\command_ux_render_profile.ps1 -Executable "$root/candidate-app.exe" -OutputDirectory "$root/illustration" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits 1000 -Scalability -ScaleScreenshots -AllowOtherGame -IdleLauncherIds @(27968,33220)
```

The checks below compare start and end digests and the per-frame workload across the two executables. The image conversion uses the function above.

```powershell
python -B tools/analyse_scalability.py "$root/pairedmix" "$root/mix" --counts 1000 20000 > "$root/comparison-1.jsonl"
if ($LASTEXITCODE) {exit 1}
python -B tools/analyse_scalability.py "$root/pairedmix2" "$root/mix" --counts 5000 10000 > "$root/comparison-2.jsonl"
if ($LASTEXITCODE) {exit 1}
python -B tools/analyse_scalability.py "$root/pairedfoot" "$root/foot" > "$root/comparison-3.jsonl"
if ($LASTEXITCODE) {exit 1}
Convert-RenderCapture "$root/illustration/manual/proof-018-strategic.ppm" "E:/Project-Echelon/docs/evidence/artillery-fire-support-v1/regional.png"
```

## Evidence extraction

These two one-off checks ran from the root using Python 3. The first reads the saved logs and requires a passing result for each instrumented client path. The second reads the individual analyser reports and records nine phases for each of the 20 validated runs. In a single-prefix invocation the analyser calls the sole run `baseline` on both executables. The summary uses the executable identity to distinguish branch from baseline.

<details>
<summary>Test summaries, executable hashes and replay traces</summary>

```powershell
@'
from pathlib import Path
import json,re,hashlib
base=Path('target/afs1')
ev=Path('docs/evidence/artillery-fire-support-v1')
def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for data in iter(lambda:f.read(1<<20),b''): h.update(data)
 return h.hexdigest()
def read(name):
 b=(base/(name+'.log')).read_bytes()
 return b.decode('utf-16' if b.startswith(b'\xff\xfe') else 'utf-8-sig',errors='replace')
def choose(log,rx):
 return [line for line in log.splitlines() if re.search(rx,line)]
runs={}
for name in ["guide-fire-reserve","guide-fire-organisation","guide-fire-compare","guide-fire-classes","guide-fire-range","guide-fire-regiment","guide-fire-ammo","guide-fire-heavy","guide-fire-ai","guide-fire-reload","guide-roles-division","guide-roles-loan","guide-roles-transfer","guide-roles-transport","guide-roles-mobility","guide-roles-terrain","guide-roles-recon","guide-roles-armour","guide-redeploy-compare","guide-redeploy-division","guide-redeploy-army","guide-redeploy-front","guide-redeploy-redirect","guide-redeploy-recover","guide-redeploy-interrupt","guide-redeploy-group","guide-v12-loan","guide-march-direct","guide-v12-defended"]:
 selected='recheck-'+name if name=='guide-redeploy-compare' else 'native-'+name
 detail=read(selected)
 assert 'smoke PASS' in detail, selected
 runs[selected]=[s[:220] for s in choose(detail,'guide step|observed all|smoke PASS|Echelon (saved|loaded): name=')]
for name in ["A-assigned","B-assigned","A-unassigned","B-unassigned","A-stacked","B-stacked","A-selection","B-selection","A-redeploy","B-redeploy","wheelA","wheelB","italy"]:
 selected=('mirror-' if name.endswith(('-stacked','-selection')) else 'gates-')+name
 detail=read(selected)
 assert ('gate PASS' in detail or 'authority and selection preserved' in detail or 'overview capture: PASS' in detail),selected
 runs[selected]=[s[:300] for s in choose(detail,'gate assigned=| admission |transport admission|contact at Micro|capture tick=|hold tick=|reassembled tick=|gate PASS|wheel levels=|overview capture: PASS|box selection')]
versions=['base-app','candidate-app','checked','debug-client','probes','base-move','candidate-move','base-replay','candidate-replay']
shas={n:sha(base/(n+'.exe')) for n in versions}
traces={}
for c in ('uncommanded','hold','capture-and-hold'):
 p=c+'-authority-digests.json'
 a=sha(base/'original-replay'/p)
 assert a==sha(base/'candidate-replay'/p)
 traces[c]=a
def trial(name):return json.loads((base/(name+'.json')).read_text())['cases'][0]
original,current=trial('original-100'),trial('legacy')
assert current['restart']['checkpoint_read_from_existing_file'] and current['restart']['exact_continuation_ticks']==256
assert original['outcome']==current['outcome'] and original['restart']['final_authority_digest']==current['restart']['final_authority_digest']
totals={}
for name in ['workspace','macro','overview','guided-final','app-verified','v18-opt','v18-transport','v18-corridor']:
 detail=read(name)
 assert 'test result: FAILED' not in detail,name
 results=re.findall(r'^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;',detail,re.M)
 assert results,name
 totals[name]=dict(zip(['passed','failed','ignored'],[sum(map(int,x)) for x in zip(*results)]))
print(len(runs),'client runs',totals)
(ev/'observations.json').write_text(json.dumps(dict(executable_sha256=shas,legacy_trace_sha256=traces,checkpoint=current['restart'],test_result_lines_including_children=totals,native_probes=runs),indent=2)+'\n',encoding='utf-8')
'@ | python -B -
```

</details>

<details>
<summary>Native timings, memory, simulation state and work</summary>

```powershell
@'
from pathlib import Path
import json, csv
ev=Path("docs/evidence/artillery-fire-support-v1")
r=Path('target/afs1')
def extract(label,n):
 name='pairedmix2' if label=='pairedmix' and n in (5000,10000) else label
 p=r/f"{name}-{n}"
 lines=[json.loads(l) for l in p.with_suffix('.jsonl').read_text().splitlines()]
 m=lines[0]
 source,=(p/'manual').glob("ech-timing*.txt")
 flags=[l for l in source.read_text(encoding='utf8').splitlines() if l.startswith(('ECH_SCALE_ARTILLERY','ECH_SCALE_ROLES','ECH_SCALE_REDEPLOY','artillery_','operational_guns'))]
 if label=='guns':
  assert flags.count('ECH_SCALE_ARTILLERY=1')==2 and flags.count('ECH_SCALE_REDEPLOY=Some("1")')==2,flags
  assert flags.count(f'artillery_battalions={n//10}')==2 and flags.count(f'operational_guns={n//10*12}')==2,flags
  assert int([s for s in flags if s.startswith('artillery_pulses=')][-1].split('=')[1])>0
 if label in ['pairedmix','mix']:assert flags.count('ECH_SCALE_ROLES=1')==2 and flags.count('ECH_SCALE_REDEPLOY=Some("1")')==2
 md=json.loads((p/'run.json').read_text(encoding='utf-8-sig'))
 assert md["executableSha256"]==m['executable_sha256']
 m['side']='baseline' if label.startswith('paired') else 'branch'
 m['capture']=p.name
 m['role_flags']=flags
 m['map_sha256']=md["mapSha256"]
 m['co_resident_games']=len(md['coResidentGames'])
 m["peak_sampled_MiB"]=round(max(int(entry['workingBytes']) for entry in csv.DictReader((p/'manual/memory-timeline.csv').open(encoding='utf-8-sig')) if entry['workingBytes'])/2**20,1)
 keys='samples faces_max live_entities_max views frame_ms fps tick_ms rss_MiB private_MiB micro_visits macro_visits image_writes image_clone_bytes ticks backlog_max discarded_ns roots_added moving_peak battles_peak active_movement_frames active_battle_frames'.split()
 phases='strategic operational tactical crowded wheel selection movement.active dense combat'.split()
 m['phases']={l['phase']:{k:l['baseline']['runs'][0][k] for k in keys} for l in lines[1:] if l['phase'] in phases}
 s=m['phases']
 assert m['ticks']==368 and len(s)==len(phases)
 assert m['co_resident_games']==0 and not any(k['discarded_ns'] or k['backlog_max'] for k in s.values())
 print(label,n, 'FPS',*[round(s[k]['fps'],1) for k in ['strategic','operational','tactical','crowded','wheel','movement.active','combat']], 'movement',list(s['movement.active']['frame_ms'].values()),'admit',round(m['movement_admission_ms'],1), 'MiB',m['peak_sampled_MiB'], 'backlog',max(v['backlog_max'] for v in s.values()),'discard',sum(v['discarded_ns'] for v in s.values()))
 return m
nrs=[1000,5000,10000,20000]
full={label:{n:extract(label,n) for n in nrs} for label in ['pairedfoot','foot','pairedmix','mix','guns']}
for a,b in [('pairedfoot','foot'),('pairedmix','mix')]:
 for n,trial in full[a].items():
  assert trial['authority']==full[b][n]['authority']
  assert trial['map_sha256']==full[b][n]['map_sha256']
  for phase in trial['phases']:
   v=trial['phases'][phase]
   w=full[b][n]['phases'][phase]
   if (v['micro_visits'],v['macro_visits'],v['image_writes'],v['roots_added'])!=(w['micro_visits'],w['macro_visits'],w['image_writes'],w['roots_added']):
    print('presentation difference',n,a,phase,[(k,v[k],w[k]) for k in ['micro_visits','macro_visits','image_writes','roots_added'] if v[k]!=w[k]])
for n,v in full['guns'].items():
 assert v['authority']!=full['pairedfoot'][n]['authority']
 assert len({v['executable_sha256'],full['foot'][n]['executable_sha256']})==1
 print(n,'movement',v["phases"]['movement.active']['samples'],'ticks ms', v['phases']['movement.active']['tick_ms'],'combat',v['phases']['combat']['frame_ms'],'wheel',v['phases']['wheel']['frame_ms'])
(ev/"native.json").write_text(json.dumps(full,indent=2)+"\n",encoding='utf8')
'@ | python -B -
```

</details>
