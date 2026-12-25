# Project Echelon · Commands for Specialised Battalion Roles V1

Run from the repository root in Windows PowerShell. Each block used a
fresh shell with the following environment. The V3 and historical inputs
are local fixtures, read in place. The project build directory is set by
the machine's existing Cargo configuration. These paths are specific to
this verification machine. Use a fresh output root when repeating a run.

```powershell
$root='E:\Project-Echelon\target\sbr1'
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

## Baseline

`git status --short --branch`, `git rev-parse HEAD` and the remote
reference check established `ae2519e5e5f69e58c046c89e7a290c6582cc61c1`
as the base. The first four copies below preserve the existing binaries
from that tree before any feature build. The native comparison uses
the same `Invoke-ScaleTrial` procedure for each executable. The raw
launcher samples live under the ignored output root.

```powershell
New-Item -ItemType Directory -Force "$root/isolated/saves","$root/isolated/prefs" | Out-Null
Copy-Item "$release/release/ech_app.exe" "$root/base-app.exe"
Copy-Item "$build/debug/ech_app.exe" "$root/base-debug.exe"
Copy-Item "$release/release/examples/formation_movement_benchmark.exe" "$root/base-move.exe"
Copy-Item "$release/release/examples/v3_playable_benchmark.exe" "$root/base-replay.exe"
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,base-debug,play,game,gate -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}

$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial base-app before 20000
$env:ECH_SCALE_REDEPLOY=$null
Invoke-ScaleTrial base-app old @(1000,5000,10000,20000)
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/manual.echsave" "--output=$root/base-100.json"
if ($LASTEXITCODE) {exit 1}
& "$root/base-move.exe" --player --divisions=100 --shared-choke --ticks=400 --repeats=1 "--output=$root/base-choke.json"
foreach ($n in 500,1000,2000) {& "$root/base-move.exe" --player --divisions=200 "--total-divisions=$n" --repeats=1 "--output=$root/base-$n.json"; if ($LASTEXITCODE) {exit 1}}
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/base-replay"
```

## Simulation, formatting and integration

The first transfer test deliberately failed on the old path with
“Empty Army HQ still occupies a hex”. It then passed. Three existing
rapid-assignment tests assumed that an emptied Army retained its people
on the map. Their shared fixture now requests retention explicitly.
All passed in the workspace run. The retirement tests cover both settings.

```powershell
cargo fmt -p ech_sim
cargo test -p ech_sim --lib transferring_the_last_corps
cargo test -p ech_sim --lib handoff
cargo test -p ech_sim --lib
cargo test -p ech_sim --lib specialised_roles_ -- --ignored --nocapture
cargo test -p ech_sim --lib handoff::tests::retirement
rustfmt --edition 2024 --config skip_children=true crates/ech_app/src/clock.rs crates/ech_app/src/guided.rs crates/ech_app/src/guided/roles.rs crates/ech_app/src/operational_ui/dossier/model.rs
```

The detached clean acceptance checkout points at `cced5b1`. The working
copy had a separate local trailing-space edit to `presentation_probe.rs`
which was left untouched. Only formatting needed this checkout.

```powershell
Set-Location "$root/verified"
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
```

Workspace, app filters, opt-in tests and the offline tool ran at the root.
The first non-app opt-in run used the filenames `nonapp-opt.log`,
`transport.log` and `corridor.log`. The final run uses the names below.
Workers are invoked by their parent tests. Historical fixture writers,
standalone measurement filters and idle profiling were excluded as shown.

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
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/v17-opt.log"
if ($LASTEXITCODE) {Get-Content "$root/v17-opt.log" -Tail 50;exit 1}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/v17-transport.log"
if ($LASTEXITCODE) {Get-Content "$root/v17-transport.log" -Tail 55;exit 1}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/v17-corridor.log"
Get-Content "$root/v17-corridor.log" -Tail 20;exit $LASTEXITCODE
```

## Release comparison and movement trials

The simulation workers use one untimed reference trial and two timed
repeats for the role matrix. The confirmation repeated the most costly
mixed case with the final simulation. The independent diagnostic binaries
and how to build them are described in [countdowns.md](countdowns.md).

```powershell
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release
if ($LASTEXITCODE -ne 0) { exit 1 }
Copy-Item "$release/release/examples/formation_movement_benchmark.exe" "$root/candidate-move.exe"
Copy-Item "$release/release/examples/v3_playable_benchmark.exe" "$root/candidate-replay.exe"
& "$root/candidate-replay.exe" --ticks=600 --repeats=2 "--output=$root/candidate-replay"
if ($LASTEXITCODE) {exit 1}
foreach ($case in 'uncommanded','hold','capture-and-hold') {
$ref=(Get-FileHash "$root/base-replay/$case-authority-digests.json").Hash
$new=(Get-FileHash "$root/candidate-replay/$case-authority-digests.json").Hash
if ($ref -ne $new) {throw "Replay mismatch $case"}
"$case matched $ref"
}
& "$root/candidate-move.exe" --player --divisions=100 --repeats=1 "--read-checkpoint=$root/manual.echsave" "--output=$root/legacy.json"

$base=(Get-Content "$root/base-100.json" -Raw | ConvertFrom-Json).cases[0]
$parsed=(Get-Content "$root/legacy.json" -Raw | ConvertFrom-Json).cases[0]
if ($base.restart.final_authority_digest -ne $parsed.restart.final_authority_digest -or $base.outcome.arrivals_digest -ne $parsed.outcome.arrivals_digest) {throw 'Legacy mismatch'}
foreach ($case in 'mass','mixed','march','combat','loans') {
 & ./tools/formation_movement_profile.ps1 -Executable "$root/candidate-move.exe" -OutputDirectory "$root/headless" -Divisions @(100,500,1000,2000) -Strategic $case -Roles -Repeats 2
 if (!$?) {throw "$case failed"}
}
python -B tools/summarise_battalion_roles.py target/sbr1/headless
foreach ($mode in 'd-base','d-opt') { & ./tools/formation_movement_profile.ps1 -Executable "$root/$mode.exe" -OutputDirectory "$root/$mode-20k" -Divisions @(2000) -Strategic mixed -Repeats 2
if (!$?) {exit 1} }
& ./tools/formation_movement_profile.ps1 -Executable "$root/candidate-move.exe" -OutputDirectory "$root/confirmed" -Divisions @(2000) -Strategic mixed -Roles -Repeats 2
if (!$?) {exit 1}
$a=Get-Content "$root/headless/roles-mixed-2000-divisions.json" -Raw |ConvertFrom-Json
$b=Get-Content "$root/confirmed/roles-mixed-2000-divisions.json" -Raw |ConvertFrom-Json
if($a.final_digest -ne $b.final_digest) {throw "different digest $($b.final_digest)"}
$b.final_digest
```

## Native window probes

Run in a fresh shell so no performance flags or passive-input variables
carry over. The debug probe runs through the menu, actual rendered
buttons, pointer edges and map picking. Each test must produce its own
success line. A process exit alone is insufficient. The first full set
uses the corrected targets. The second set reruns all eight role lessons
after tightening the observer. The initial march and dissolution trials
before these fixes are excluded from acceptance.

```powershell
cargo build --locked --offline -p ech_app
Copy-Item "$build/debug/ech_app.exe" "$root/game.exe"
function Invoke-PresentationTrials($binary, $prefix, $cases) {
    $env:ECH_HELP_AUDIT='1'

    foreach ($case in $cases) {
        $name="$prefix-$case"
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
Invoke-PresentationTrials 'game' 'final' @('guide-roles-division','guide-roles-loan','guide-roles-transfer','guide-roles-transport','guide-roles-mobility','guide-roles-terrain','guide-roles-recon','guide-roles-armour','guide-redeploy-compare','guide-redeploy-division','guide-redeploy-army','guide-redeploy-front','guide-redeploy-redirect','guide-redeploy-recover','guide-redeploy-interrupt','guide-redeploy-group','A-redeploy','B-redeploy','wheelA','wheelB','italy')
cargo build -p ech_app
Copy-Item "$build/debug/ech_app.exe" "$root/checked.exe"
Invoke-PresentationTrials 'checked' 'checked' @('guide-roles-division','guide-roles-loan','guide-roles-transfer','guide-roles-transport','guide-roles-mobility','guide-roles-terrain','guide-roles-recon','guide-roles-armour')
```

The Windows desktop probes used this separate passive launch and repeated
it with `desktop2` replacing `desktop`. Both reached the HQ prompt. The
desktop client listed the game but could not return window state on either
attempt. The passive probes timed out before a verified desktop gesture.

```powershell
$env:ECH_AUTHORITY_PASSIVE='1'
$env:ECH_AUTHORITY_GATE='redeploy'
$env:ECH_FORMATION_MARCH_CAPTURE="$root/desktop"
New-Item -ItemType Directory -Path "$root/desktop" -Force|Out-Null
Copy-Item -LiteralPath "$root/game.exe" -Destination "$root/desktop-game.exe"
$p=Start-Process -FilePath "$root/desktop-game.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -RedirectStandardError "$root/desktop.log" -RedirectStandardOutput "$root/desktop.out" -PassThru
$p.Id
Start-Sleep -Seconds 5
Get-Content "$root/desktop.log" -Tail 4|ForEach-Object {$_.Substring(0,[Math]::Min(200,$_.Length))}
```

These commands transcode the captured framebuffer pixels to PNG.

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
Convert-RenderCapture "$root/checked-guide-roles-mobility/stage-1.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/mobility.png"
Convert-RenderCapture "$root/checked-guide-roles-terrain/stage-1.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/terrain.png"
Convert-RenderCapture "$root/checked-guide-roles-recon/02-target.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/recon.png"
Convert-RenderCapture "$root/checked-guide-roles-armour/stage-2.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/armour.png"
Convert-RenderCapture "$root/checked-guide-roles-division/stage-0.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/division.png"
Convert-RenderCapture "$root/checked-guide-roles-loan/action-2-2.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/loan.png"
Convert-RenderCapture "$root/checked-guide-roles-transport/stage-3.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/transport.png"
Convert-RenderCapture "$root/checked-guide-roles-transfer/action-0-3.ppm" "E:/Project-Echelon/docs/evidence/specialised-battalion-roles-v1/transfer.png"
```

## Native release scale

Use the baseline function defined above in a fresh shell after other games
and builds exit. The initial build log was `candidate-release.log`.
The final build used `checked-release.log`. Separate working sets and
authority digests are collected for each physical roster. Both flags are
set only for the final specialised series.

```powershell
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/checked-release.log"
if ($LASTEXITCODE -ne 0) {Get-Content "$root/checked-release.log" -Tail 35;exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/candidate-app.exe"
Get-Content "$root/checked-release.log" -Tail 3
Invoke-ScaleTrial candidate-app after @(1000,5000,10000,20000)
$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial candidate-app aftermix 20000
$env:ECH_SCALE_ROLES='1'
Invoke-ScaleTrial candidate-app typed @(1000,5000,10000,20000)
python -B tools/analyse_scalability.py "$root/old" "$root/after" | Set-Content "$root/compared.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
python -B tools/analyse_scalability.py "$root/before" "$root/aftermix" --counts 20000 | Set-Content "$root/mix-pair.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
```

The reverse-order series used a fresh shell with the same function and
neither scale flag set. Each candidate ran immediately before its matched
baseline. Both pairs contribute to the reported ordinary-roster medians.

```powershell
foreach ($n in 20000,10000,5000,1000) {
    Invoke-ScaleTrial candidate-app reversed $n
    Invoke-ScaleTrial base-app reference $n
}
python -B tools/analyse_scalability.py "$root/old" "$root/after" --repeat "$root/reference" "$root/reversed" | Set-Content "$root/paired.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
```

## Specialist checks

[A's catalogue and integration tests](../../battalion-capabilities-v1.md),
[B's route and observer tests](../../battalion-mobility-v1.md) and
[D's independent verification](countdowns.md) include their focused
commands. C used the installed V3 directory in the detached UI checkout.

```powershell
cargo +1.98.0 fmt -p ech_app
cargo +1.98.0 test --offline -j3 -p ech_app --all-targets
cargo +1.98.0 test --offline -j3 -p ech_app macro -- --nocapture
cargo +1.98.0 test --offline -j3 -p ech_app overview -- --nocapture
cargo +1.98.0 test --offline -j3 -p ech_app specialised -- --include-ignored --nocapture
cargo +1.98.0 clippy --offline -j3 -p ech_app --all-targets --all-features -- -D warnings
```

## Publication checks

```powershell
git diff --check ae2519e HEAD
git status --short --branch
git ls-remote origin refs/heads/main refs/heads/Specialised-Battalion-Roles-V1
git push --set-upstream origin Specialised-Battalion-Roles-V1
git ls-remote origin refs/heads/main refs/heads/Specialised-Battalion-Roles-V1
```
