# Project Echelon · Combat Support V2 verification commands

These are the Windows PowerShell commands used for this installation. Run from the repository root. The paths refer to the local, read-only V3 and historical inputs. This is a record of separate invocations, including the original branch setup. For a rerun, start with the tested revision, set the environment again in each shell and choose a new output directory. The two launcher IDs in the profiling commands belonged to the existing, separate game. Check identities on the test machine before reusing any exemption.

## Preparation and archived controls

```powershell
$root='E:\Project-Echelon\target\csv2'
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
$env:PYTHONUTF8='1'
$env:ECH_ARTILLERY_V18_SAMPLE="$root/isolated/old-guide-fire-reload-saves/Artillery continuation.echsave"

git status --short --branch
git ls-remote origin refs/heads/main refs/heads/Combat-Support-V2
git fetch origin main
git rev-parse '85acfa1^{tree}' '2cec396^{tree}'
git switch -c Combat-Support-V2 85acfa18c661d98e7d102a087738c721a04c2e68
if ($LASTEXITCODE) {exit 1}
if ((Get-FileHash crates/ech_app/src/presentation_probe.rs).Hash -ne '2CD02BF5BAEF2F749D93D6713E14438E471ECC2D878330C43686B2B0CE9FCC4D'){throw 'unexpected change'}
foreach($w in 'a','b','c','d') {
 git worktree add --detach "E:/Project-Echelon/target/csv2/$w" 85acfa18c661d98e7d102a087738c721a04c2e68
 if ($LASTEXITCODE){exit 1}
}
git status --short --branch
$ErrorActionPreference='Stop'
$ref=Get-Content docs/evidence/artillery-fire-support-v1/observations.json -Raw |ConvertFrom-Json
foreach ($item in 'app','move','replay') {
 $source="target/afs1/candidate-$item.exe"
 if ((Get-FileHash $source).Hash -ne $ref.executable_sha256."candidate-$item"){throw 'Mismatched executable'}
 Copy-Item -LiteralPath $source -Destination "$root/base-$item.exe"
}
Copy-Item -LiteralPath target/afs1/probes.exe -Destination "$root/base-debug.exe"
if((Get-FileHash "$root/base-debug.exe").Hash -ne $ref.executable_sha256.probes){throw 'Wrong debug build'}
New-Item -ItemType Directory -Force -Path "$root/isolated"|Out-Null
"Baseline binary hashes matched"

```

The native runner starts one client per case. The transcript includes the late build checks used to coordinate workers. Each client gets separate save storage. The script checks deadlines. The extraction checks each log for completion, as some PowerShell process handles did not return an exit code.

```powershell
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
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/base-prefs"
Invoke-PresentationTrials 'base-app' 'old' @('guide-fire-reload','guide-fire-reserve','guide-roles-armour','guide-redeploy-division')
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/prior-replay"
if($LASTEXITCODE){exit 1}
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/prior.echsave" "--output=$root/prior.json" *> "$root/prior-player.log"
if ($LASTEXITCODE) {exit 1}

```

```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,base-debug,play,game,gate -ErrorAction SilentlyContinue | Where-Object Id -notin 28820,30536) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(28820,30536)
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}
$env:ECH_SCALE_ARTILLERY='1'
$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial base-app oldguns @(20000,1000,5000,10000)
$env:ECH_SCALE_ARTILLERY=$null
$env:ECH_SCALE_ROLES='1'
Invoke-ScaleTrial base-app oldmix @(20000,1000,5000,10000)
```

## Formatting, compilation and tests

The early app check reported two constant promotion errors for temporary unit IDs in static guide arrays. Named constants fixed both. Early support test runs exposed malformed one-child Regiment fixtures and an assertion that included an independent Division in the Army. With these corrected, the last targeted run and both integrated suites passed. A separate red/green test caught a strategic transport ETA error. See [the independent commands](headless.md#reproduction).

```powershell
cargo check -p ech_sim --all-targets
cargo check --release --locked --offline -p ech_app --target-dir $release
cargo test -p ech_sim --lib -- --include-ignored support_review combat_support engineering --nocapture --test-threads=1
cargo check -p ech_app --all-targets
cargo fmt -p ech_sim
rustfmt --edition 2024 --config skip_children=true crates/ech_app/src/guided.rs crates/ech_app/src/guided/roles.rs crates/ech_app/src/guided/redeployment.rs crates/ech_app/src/guided/fire.rs crates/ech_app/src/guided/support.rs crates/ech_app/src/session.rs crates/ech_app/src/simulation.rs crates/ech_app/src/scenario_browser_tests.rs crates/ech_app/src/scenario_catalogue/reviews.rs
rustfmt --edition 2024 --config skip_children=true crates/ech_app/src/timing_capture.rs crates/ech_app/src/timing_capture/scale.rs
rustfmt --edition 2024 crates/ech_sim/tests/combat_support_replay.rs
cargo build -p ech_app
```

The final formatting pass used the detached tree at `730ad02` to keep the pre-existing whitespace edit intact. The other checks ran in the integration checkout. Direct rustfmt covered 41 included Rust sources.

```powershell
git worktree add --detach "$root/verified" HEAD
Set-Location "$root/verified"
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
Set-Location E:/Project-Echelon
```

Each build and test was checked for its own exit status. The redirected logs below supply the result counts. Some commands ran concurrently with a different build directory. The non-client opt-ins exclude standalone child workers, the historical fixture writer and timing-only names. The parent tests invoke their child workers.

```powershell
cargo test -p ech_sim --lib -- --include-ignored support_review combat_support engineering --nocapture --test-threads=1 *> "$root/review3.log"
if ($LASTEXITCODE) {throw "review3 failed"}
cargo test -p ech_sim --test combat_support_replay -- --ignored --nocapture *> "$root/replay3.log"
if ($LASTEXITCODE) {throw "replay3 failed"}
cargo test -p ech_app --bin ech_app -- combat_support scenario_browser_tests guided_ --include-ignored --nocapture *> "$root/scale3.log"
if ($LASTEXITCODE) {throw "scale3 failed"}
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release *> "$root/release-workers.log"
if ($LASTEXITCODE) {throw "release-workers failed"}
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/release-client.log"
if ($LASTEXITCODE) {throw "release-client failed"}
cargo check --workspace --all-targets *> "$root/check.log"
if ($LASTEXITCODE) {throw "check failed"}
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy.log"
if ($LASTEXITCODE) {throw "clippy failed"}
cargo test --workspace --all-targets *> "$root/workspace.log"
if ($LASTEXITCODE) {throw "workspace failed"}
cargo test -p ech_app macro -- --nocapture *> "$root/macro.log"
if ($LASTEXITCODE) {throw "macro failed"}
cargo test -p ech_app overview -- --nocapture *> "$root/overview.log"
if ($LASTEXITCODE) {throw "overview failed"}
cargo test -p ech_app --bin ech_app -- --include-ignored redeploy guided_ combat_support *> "$root/guided.log"
if ($LASTEXITCODE) {throw "guided failed"}
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker *> "$root/app-opt.log"
if ($LASTEXITCODE) {throw "app-opt failed"}
cargo run -p ech_mapgen *> "$root/mapgen.log"
if ($LASTEXITCODE) {throw "mapgen failed"}
cargo build --locked --offline -p ech_app *> "$root/debug.log"
if ($LASTEXITCODE) {throw "debug failed"}
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/v19-opt.log"
if ($LASTEXITCODE) {throw "v19-opt failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/v19-transport.log"
if ($LASTEXITCODE) {throw "v19-transport failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/v19-corridor.log"
if ($LASTEXITCODE) {throw "v19-corridor failed"}
```

## Specialist checks

The prefixes below apply inside the respective detached checkout. All used Rust 1.98.0, the same V3 package and offline dependencies. The independent movement, allocation, replay and timing commands are in [headless.md](headless.md#reproduction). These focused checks overlap the primary verification.

```powershell
Set-Location "$root/a"
cargo +1.98.0 test -p ech_sim --lib --offline --target-dir E:/Project-Echelon/target/csv2/abuild -j2 -- battalion::tests artillery combat_support --test-threads=1
cargo +1.98.0 test -p ech_sim --lib --offline --target-dir E:/Project-Echelon/target/csv2/abuild -j2 -- battalion::tests artillery combat_support --ignored --test-threads=1 --nocapture
cargo +1.98.0 clippy -p ech_sim --lib --tests --offline --target-dir E:/Project-Echelon/target/csv2/abuild -j2 -- -D warnings
cargo +1.98.0 fmt --all -- --check
git diff --check
Set-Location "$root/b"
cargo +1.98.0 fmt --all -- --check
rustfmt +1.98.0 --edition 2024 --check crates/ech_sim/src/state/engineering.rs crates/ech_sim/src/state/engineering/tests.rs crates/ech_sim/src/rivers.rs crates/ech_sim/src/movement.rs crates/ech_sim/src/movement/formation_routing.rs
git diff --check
cargo +1.98.0 clippy --offline --target-dir E:/Project-Echelon/target/csv2/bbuild -j2 -p ech_sim --lib --tests -- -D warnings
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/csv2/bbuild -j2 -p ech_sim --lib engineering -- --test-threads=2 --nocapture
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/csv2/bbuild -j2 -p ech_sim --lib -- engineering rivers movement formation_routing redeployment combat_support fire_support artillery --test-threads=2
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/csv2/bbuild -j2 -p ech_sim --lib -- engineering rivers movement formation_routing redeployment combat_support fire_support artillery --ignored --test-threads=1
Set-Location "$root/c"
cargo +1.98.0 test --offline -j3 --target-dir E:/Project-Echelon/target/afs1/dbuild -p ech_sim --lib combat_support_ -- --include-ignored --nocapture
cargo +1.98.0 test --offline -j3 --target-dir E:/Project-Echelon/target/afs1/dbuild -p ech_sim --lib artillery_ -- --include-ignored --nocapture
cargo +1.98.0 test --offline -j3 --target-dir E:/Project-Echelon/target/afs1/dbuild -p ech_sim --lib -- --test-threads=3
cargo +1.98.0 clippy --offline -j3 --target-dir E:/Project-Echelon/target/afs1/dbuild -p ech_app -p ech_sim --all-targets --all-features -- -D warnings
cargo +1.98.0 fmt --all -- --check
rustfmt +1.98.0 --edition 2024 --check crates/ech_sim/src/state/offensive_execution_tests.rs
Set-Location E:/Project-Echelon
```

## Native input

The first debug client exercised the new lessons before the final result captions. The desktop trial used a separate copy. The following blocks reuse the presentation helper above. Start a fresh shell with the preparation environment for each block.

```powershell
Copy-Item "$build/debug/ech_app.exe" "$root/trainer.exe"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/first-prefs"
Invoke-PresentationTrials 'trainer' 'first' @('guide-support-at','guide-support-armour','guide-support-aa','guide-support-division','guide-support-defence','guide-support-crossing','guide-support-loan','guide-support-reload','guide-support-transport')

```

```powershell
$env:ECH_AUTHORITY_PASSIVE='1'
$env:ECH_AUTHORITY_GATE='redeploy'
$env:ECH_FORMATION_MARCH_CAPTURE="$root/desktop"
New-Item -ItemType Directory -Path "$root/desktop" -Force|Out-Null
Copy-Item -LiteralPath "$root/trainer.exe" -Destination "$root/desktop-game.exe"
$p=Start-Process -FilePath "$root/desktop-game.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -RedirectStandardError "$root/desktop.log" -RedirectStandardOutput "$root/desktop.out" -PassThru
$p.Id
Start-Sleep -Seconds 5
Get-Content "$root/desktop.log" -Tail 4|ForEach-Object {$_.Substring(0,[Math]::Min(200,$_.Length))}
```

Windows Computer Use selected the single returned `desktop-game.exe` window, verified its title and refreshed the screenshot after each action. On this display the coordinate sequence was a click and double-click at (834, 395), **Parent** at (907, 632), **Redeploy** at (449, 526), right-click at (834, 293), speed five at (1252, 76) and Resume at (951, 75). A capture error required reacquiring the window. With the clock still paused, Space started the journey. Resume plan at (532, 527) required a retry at (536, 534). The isolated client confirmed release, logged PASS and exited. Positions depend on the active display and layout.

```powershell
$until=[datetime]::UtcNow.AddMinutes(12)
while (!(Select-String -Path "$root/release-client.log" -Pattern 'Finished .release. profile' -Quiet)) {
  if([DateTime]::UtcNow -gt $until -or (Select-String -Path "$root/release-client.log" -Pattern '^error' -Quiet)){throw "Release build unavailable"}
  Start-Sleep -Seconds 4
}
Copy-Item "$release/release/ech_app.exe" "$root/candidate-app.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/native-prefs"
Invoke-PresentationTrials 'candidate-app' 'native' @('guide-support-at','guide-support-armour','guide-support-aa','guide-support-division','guide-support-defence','guide-support-crossing','guide-support-loan','guide-support-reload','guide-support-transport','guide-fire-reserve','guide-fire-organisation','guide-fire-compare','guide-fire-classes','guide-fire-range','guide-fire-regiment','guide-fire-ammo','guide-fire-heavy','guide-fire-ai','guide-fire-reload','guide-roles-division','guide-roles-loan','guide-roles-transfer','guide-roles-transport','guide-roles-mobility','guide-roles-terrain','guide-roles-recon','guide-roles-armour','guide-redeploy-compare','guide-redeploy-division','guide-redeploy-army','guide-redeploy-front','guide-redeploy-redirect','guide-redeploy-recover','guide-redeploy-interrupt','guide-redeploy-group','guide-v12-loan','guide-march-direct','guide-v12-defended')

$until=[datetime]::UtcNow.AddMinutes(12)
while (!(Test-Path "$root/debug.log") -or !(Select-String -Path "$root/debug.log" -Pattern 'Finished .dev. profile' -Quiet)) {
  if([DateTime]::UtcNow -gt $until){throw "Debug build unavailable"}
  Start-Sleep -Seconds 4
}
Copy-Item "$build/debug/ech_app.exe" "$root/debug-client.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/gates-prefs"
Invoke-PresentationTrials 'debug-client' 'gates' @('A-assigned','B-assigned','A-unassigned','B-unassigned','A-stacked','B-stacked','A-selection','B-selection','A-redeploy','B-redeploy','wheelA','wheelB','italy')
```

The full 1920 × 1080 PPM frames were encoded as PNG. The saved images use the original pixels.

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
Convert-RenderCapture "$root/native-guide-support-at/01-choice.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/choice.png"
Convert-RenderCapture "$root/native-guide-support-armour/stage-1.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/armour.png"
Convert-RenderCapture "$root/native-guide-support-at/stage-1.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/at.png"
Convert-RenderCapture "$root/native-guide-support-at/05-complete.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/supported.png"
Convert-RenderCapture "$root/native-guide-support-loan/action-1-3.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/loan.png"
Convert-RenderCapture "$root/native-guide-support-crossing/05-complete.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/crossing.png"
Convert-RenderCapture "$root/native-guide-support-defence/stage-1.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/defence.png"
Convert-RenderCapture "$root/native-guide-support-aa/stage-1.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/aa.png"
Convert-RenderCapture "$root/native-guide-support-division/stage-2.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/division.png"
Convert-RenderCapture "$root/native-guide-support-transport/stage-5.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/transport.png"
Convert-RenderCapture "$root/native-guide-support-reload/loaded.ppm" "E:/Project-Echelon/docs/evidence/combat-support-v2/reload.png"
```

## Replay and timing

The initial worker pass checked outcomes against the independently instrumented version. Timing from this pass overlapped compilation and is excluded from the serial results.

```powershell
$ErrorActionPreference='Stop'
Copy-Item "$release/release/examples/formation_movement_benchmark.exe" "$root/candidate-move.exe"
Copy-Item "$release/release/examples/v3_playable_benchmark.exe" "$root/candidate-replay.exe"
& "$root/candidate-move.exe" --player --divisions=100 --repeats=1 "--read-checkpoint=$root/prior.echsave" "--output=$root/legacy.json" > "$root/legacy.log"
if($LASTEXITCODE){exit 1}
& "$root/candidate-replay.exe" --ticks=600 --repeats=2 "--output=$root/candidate-replay"
if ($LASTEXITCODE) {exit 1}
foreach($file in Get-ChildItem "$root/prior-replay" -Filter '*-authority-digests.json'){
 if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash "$root/candidate-replay/$($file.Name)").Hash){throw "Changed $file"}
 "Matched $file"
}
foreach($case in 'loans','combat','mass','mixed'){
 foreach($count in 100,500,1000,2000){
    & "$root/candidate-move.exe" "--strategic=$case" --support "--divisions=$count" --repeats=1 --ticks=280 "--output=$root/final-$case-$count.json" > "$root/final-$case-$count.log"
    if ($LASTEXITCODE) {exit 1}
    "Validated $case $count"
 }
}
```

The allocation companion uses the standalone helper in [the independent report](headless.md#reproduction), saved as `$root/d/target/alloc.py`. The measurement process links the final simulation and wraps the system allocator. No allocator change is compiled into the game.

```powershell
cargo +1.98.0 build --offline --locked --target-dir "$root/dbuild" -j2 --release -p ech_sim --example formation_movement_benchmark *> "$root/final-alloc.log"
if ($LASTEXITCODE) {Get-Content "$root/final-alloc.log" -Tail 5;exit 1}
python -B "$root/d/target/alloc.py" "$root/dbuild" csv2/counted
if ($LASTEXITCODE) {exit 1}
foreach($case in 'mass','mixed','combat','loans'){
 foreach($count in 100,500,1000,2000){
    & "$root/counted/counter.exe" "--strategic=$case" --support "--divisions=$count" --repeats=1 --ticks=280 "--output=$root/counted/$case-$count.json" > "$root/counted/$case-$count.log"
    if ($LASTEXITCODE) {exit 1}
    "Counted $case $count"
 }
}
```

The final serial runs waited for functional testing, allocation runs and builds to finish before launching a client or worker.

```powershell
$until=[datetime]::UtcNow.AddMinutes(35)
while ((!(Test-Path "$root/gates-italy.log")) -or (!(Test-Path "$root/v19-corridor.log")) -or ($null -ne (Get-Process cargo,rustc,debug-client,candidate-app,counter -ErrorAction SilentlyContinue |Where-Object Id -notin 28820,30536))) {
 if([DateTime]::UtcNow -gt $until) {throw "Other trials still active"}
 Start-Sleep -Seconds 4
}
Get-Date -Format o
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,candidate-app,debug-client,candidate-move,counter -ErrorAction SilentlyContinue | Where-Object Id -notin 28820,30536) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(28820,30536)
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}

$env:ECH_SCALE_REDEPLOY='1'
$env:ECH_SCALE_SUPPORT='1'
Invoke-ScaleTrial candidate-app support @(1000,5000,10000,20000)
$env:ECH_SCALE_SUPPORT=$null
$env:ECH_SCALE_ARTILLERY='1'
Invoke-ScaleTrial candidate-app guns @(20000,1000,5000,10000)
$env:ECH_SCALE_ARTILLERY=$null
$env:ECH_SCALE_ROLES='1'
Invoke-ScaleTrial candidate-app mix @(20000,1000,5000,10000)
foreach ($case in 'mixed','mass','combat','loans') {
   & ./tools/formation_movement_profile.ps1 -Executable "$root/candidate-move.exe" -OutputDirectory "$root/quiet" -Divisions @(100,500,1000,2000) -Strategic $case -Support -Repeats 2 -Ticks 280
   if (!$?) {exit 1}
}
foreach ($case in 'mixed','mass') {
   foreach ($name in 'candidate','base') {
      & ./tools/formation_movement_profile.ps1 -Executable "$root/$name-move.exe" -OutputDirectory "$root/quiet-$name" -Divisions @(2000) -Strategic $case -Artillery -Repeats 2 -Ticks 280
      if (!$?) {exit 1}
   }
}
```

The last two workers repeat the original six-role control from the Artillery V1 investigation with 7,361,893 admission nodes. The trigger below waits for the previous workers to finish.

```powershell
$until=[datetime]::UtcNow.AddMinutes(15)
while (!(Test-Path "$root/quiet-base/artillery-mass-process-memory.json")) {
    if ([datetime]::UtcNow -gt $until) {throw 'Serial sequence pending'}
    Start-Sleep -Seconds 3
}
foreach ($name in 'base','candidate') {
    & ./tools/formation_movement_profile.ps1 -Executable "$root/$name-move.exe" -OutputDirectory "$root/quiet-$name" -Divisions @(2000) -Strategic mixed -Roles -Ticks 280 -Repeats 2
    if (!$?) {exit 1}
}
```

The paired analyser additionally compares the camera and authority evidence for the existing rosters. Run after all captures complete.

```powershell
foreach ($case in 'mix','guns') {
    python -B tools/analyse_scalability.py "$root/old$case" "$root/$case" | Set-Content "$root/pairs-$case.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
}
```

## Evidence checks

Use Python 3.11 or newer. This script reads the actual worker outputs, requires the recorded native observations, verifies repeat digests and counts and writes the three machine-readable reports. `headless.json` contains the earlier independent measurements. A fresh run needs its own archived controls. The script compares the final revision with the earlier matrix, allowing the changed number of leaf-summary refreshes after the deployment correction.

<details>
<summary>Extract observations, native frames and final simulation results</summary>

```powershell
@'
from pathlib import Path
import json, re, hashlib, csv

r = Path("target/csv2")
ev = Path("docs/evidence/combat-support-v2")
counts = [1000, 5000, 10000, 20000]


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def log(name):
    raw = (r / (name + ".log")).read_bytes()
    return raw.decode("utf-16" if raw.startswith(b"\xff\xfe") else "utf-8-sig", errors="replace")


def save(name, value):
    (ev / (name + ".json")).write_text(json.dumps(value, indent=2) + "\n", encoding="utf8")


def check_logs():
    totals = {}
    for key in ("workspace", "macro", "overview", "guided", "app-opt", "review3",
                "replay3", "scale3", "v19-opt", "v19-transport", "v19-corridor"):
        detail = log(key)
        results = re.findall(r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;", detail, re.M)
        assert results and "test result: FAILED" not in detail, key
        totals[key] = dict(zip(("passed", "failed", "ignored"),
                               [sum(map(int, group)) for group in zip(*results)]))
        totals[key]["result_lines"] = len(results)
    for key in ("release-client", "release-workers", "check", "clippy", "debug", "mapgen"):
        assert "Finished " in log(key) and "\nwarning:" not in log(key), key
    runs = {}
    for name in GUIDES + GATES + ["desktop"]:
        detail = log(name)
        if "guide-" in name:
            assert "smoke PASS" in detail, name
            if "-support-" in name:
                assert "observed all" in detail, name
        else:
            assert any(term in detail for term in ("gate PASS", "authority and selection preserved",
                                                  "overview capture: PASS")), name
        runs[name] = [line for line in detail.splitlines() if re.search(
            "guide step|recipients=|initial fronts=|occupants=|observed all|smoke PASS|Echelon (saved|loaded): name=|gate assigned=| admission |"
            "contact at Micro|capture tick=|hold tick=|reassembled tick=|gate PASS|wheel levels=|"
            "overview capture: PASS|box selection|OS release expected|toolbar: .* clicked", line)]
    traces = {}
    for scenario in ("uncommanded", "hold", "capture-and-hold"):
        file = scenario + "-authority-digests.json"
        digest = sha(r / "candidate-replay" / file)
        assert digest == sha(r / "prior-replay" / file)
        traces[scenario] = digest
    prior, live = [load(r / (name + ".json"))["cases"][0] for name in ("prior", "legacy")]
    assert live["restart"]["checkpoint_read_from_existing_file"]
    assert live["restart"]["exact_continuation_ticks"] == 256
    assert live["restart"]["final_authority_digest"] == prior["restart"]["final_authority_digest"]
    assert live["outcome"] == prior["outcome"]
    binaries = ("base-app", "base-debug", "base-move", "base-replay", "trainer", "candidate-app",
                "candidate-move", "candidate-replay", "debug-client", "counted/counter")
    hashes = {name: sha(r / (name + ".exe")) for name in binaries}
    save("observations", dict(executable_sha256=hashes, test_results_including_children=totals,
                              legacy_trace_sha256=traces, restart=live["restart"],
                              outcome=live["outcome"], client_runs=runs))
    print(len(runs), "observed sessions", totals)


def verify_case(report, reference):
    assert report["equal_final_authority_and_work"]
    for key in ("final_digest", "outcome", "artillery", "specialists", "units", "workload"):
        assert report.get(key) == reference.get(key), key


def read_trial(folder, kind, case, n):
    report = load(folder / f"{kind}-{case}-{n // 10}-divisions.json")
    memory = load(folder / f"{kind}-{case}-process-memory.json")
    report["memory"] = next(x for x in memory if x["divisions"] == n // 10)
    return report


def allocation_report(report):
    timing, = report["timings"]
    data = [values for _, values in timing["allocation_ticks"]]
    assert len(data) == report["outcome"]["ticks_delivered"] == 280
    return dict(calls_and_requested_bytes_admission=timing["allocation_admission"],
                calls_and_requested_bytes_ticks=list(map(sum, zip(*data))),
                maximum_calls_per_tick=max(x[0] for x in data),
                maximum_bytes_per_tick=max(x[1] for x in data))


def check_workers():
    trials = {}
    earlier = load(ev / "headless.json")
    for case in ("mixed", "mass", "combat", "loans"):
        for n in counts:
            key = f"{case}-{n}"
            old = earlier["support"][key]
            current = read_trial(r / "quiet", "support", case, n)
            repeat = load(r / f"final-{case}-{n // 10}.json")
            counted = load(r / "counted" / f"{case}-{n // 10}.json")
            verify_case(current, repeat)
            verify_case(counted, repeat)
            assert old["final_digest"] == current["final_digest"]
            assert all(v == old["outcome"][k] for k, v in current["outcome"].items()
                       if k != "summary_units")
            current["allocation"] = allocation_report(counted)
            trials[key] = current
        if case in ("mixed", "mass"):
            for revision in ("base", "candidate"):
                current = read_trial(r / ("quiet-" + revision), "artillery", case, 20000)
                old = earlier["artillery"][case]["baseline" if revision == "base" else "integrated"]
                verify_case(current, old)
                trials[f"{revision}-{case}"] = current
    for revision in ("base", "candidate"):
        current = read_trial(r / ("quiet-" + revision), "roles", "mixed", 20000)
        assert current["outcome"]["admission_nodes"] == 7361893
        assert current["outcome"]["arrived"] == 20000
        assert current["equal_final_authority_and_work"]
        trials[revision + "-roles"] = current
    a, b = trials["base-roles"], trials["candidate-roles"]
    assert a["final_digest"] == b["final_digest"]
    assert all(v == b["outcome"][k] for k, v in a["outcome"].items() if k != "summary_units")
    save("final-workers", trials)
    print("Verified", len(trials), "serial worker cases")


def read_scale(label, n):
    folder = r / f"{label}-{n}"
    lines = [json.loads(line) for line in folder.with_suffix(".jsonl").read_text().splitlines()]
    m = lines[0]
    file, = (folder / "manual").glob("ech-timing*.txt")
    flags = [line for line in file.read_text(encoding="utf8").splitlines() if line.startswith(
        ("ECH_SCALE_", "artillery_", "operational_guns", "specialists=", "anti_tank_duties=",
         "engineer_duties=", "air_duties="))]
    assert flags.count('ECH_SCALE_REDEPLOY=Some("1")') == 2
    if label.endswith("mix"):
        assert flags.count("ECH_SCALE_ROLES=1") == 2
    else:
        assert flags.count("ECH_SCALE_ARTILLERY=1") == 2
        assert flags.count(f"artillery_battalions={n // 10}") == 2
        assert int([s for s in flags if s.startswith("artillery_pulses=")][-1].split("=")[1]) > 0
    if label == "support":
        assert flags.count("ECH_SCALE_SUPPORT=1") == flags.count("air_duties=0") == 2
        for field in ("anti_tank_duties", "engineer_duties"):
            assert int([s for s in flags if s.startswith(field + "=")][-1].split("=")[1]) > 0
    md = load(folder / "run.json")
    exe = "base-app" if label.startswith("old") else "candidate-app"
    assert md["executableSha256"] == m["executable_sha256"] == sha(r / (exe + ".exe")).upper()
    m.update(side=exe, capture=folder.name, role_flags=flags, map_sha256=md["mapSha256"],
             co_resident_games=len(md["coResidentGames"]))
    with (folder / "manual/memory-timeline.csv").open(encoding="utf-8-sig") as file:
        m["peak_sampled_MiB"] = round(max(int(x["workingBytes"]) for x in csv.DictReader(file)
                                          if x["workingBytes"]) / 2**20, 1)
    phases = "strategic operational tactical crowded wheel selection movement movement.active dense combat".split()
    m["phases"] = {x["phase"]: x["baseline"]["runs"][0] for x in lines[1:] if x["phase"] in phases}
    assert m["ticks"] == 368 and len(m["phases"]) == len(phases)
    assert m["four_unit_stacks"] == n // 200 * 48
    assert m["phases"]["combat"]["battles_peak"] == n // 200
    assert not any(x["discarded_ns"] or x["backlog_max"] for x in m["phases"].values())
    csv_file, = [p for p in (folder / "manual").glob("ech-timing*.csv") if "scale" not in p.name]
    with csv_file.open(encoding="utf-8-sig") as file:
        rows = list(csv.DictReader(file))
    assert len(rows) == 900
    active = range(720, 720 + m["phases"]["movement.active"]["samples"])
    largest = max(active, key=lambda i: int(rows[i + 1]["inter_frame_ns"]))
    costs = {"batch_ns": 1e6, "update_ns": 1e6, "post_update_ns": 1e6, "schedule_wall_ns": 1e6,
             "micro_update_us": 1e3, "macro_update_us": 1e3, "formation_projection_us": 1e3}
    def measure(i):
        return {key.rsplit("_", 1)[0]: int(rows[i][key]) / scale for key, scale in costs.items()}
    m["movement_ms"] = dict(slowest_frame=largest, slowest=measure(largest),
                            mean={key: round(sum(measure(i)[key] for i in active) / len(active), 4)
                                  for key in measure(largest)})
    return m


def check_scale():
    matrix = {label: {n: read_scale(label, n) for n in counts}
              for label in ("oldguns", "guns", "oldmix", "mix", "support")}
    for label in ("guns", "mix"):
        for n in counts:
            a, b = matrix["old" + label][n], matrix[label][n]
            for field in ("authority", "role_flags", "map_sha256", "ticks", "four_unit_stacks"):
                assert a[field] == b[field], (label, n, field)
            for phase, first in a["phases"].items():
                second = b["phases"][phase]
                for metric in ("views", "micro_visits", "macro_visits", "roots_added",
                               "image_writes", "image_bytes", "faces_max"):
                    assert first[metric] == second[metric], (label, n, phase, metric)
    save("native", matrix)
    print("Verified", len(matrix) * len(counts), "render trials")


GUIDES = [
    "native-guide-support-at",
    "native-guide-support-armour",
    "native-guide-support-aa",
    "native-guide-support-division",
    "native-guide-support-defence",
    "native-guide-support-crossing",
    "native-guide-support-loan",
    "native-guide-support-reload",
    "native-guide-support-transport",
    "native-guide-fire-reserve",
    "native-guide-fire-organisation",
    "native-guide-fire-compare",
    "native-guide-fire-classes",
    "native-guide-fire-range",
    "native-guide-fire-regiment",
    "native-guide-fire-ammo",
    "native-guide-fire-heavy",
    "native-guide-fire-ai",
    "native-guide-fire-reload",
    "native-guide-roles-division",
    "native-guide-roles-loan",
    "native-guide-roles-transfer",
    "native-guide-roles-transport",
    "native-guide-roles-mobility",
    "native-guide-roles-terrain",
    "native-guide-roles-recon",
    "native-guide-roles-armour",
    "native-guide-redeploy-compare",
    "native-guide-redeploy-division",
    "native-guide-redeploy-army",
    "native-guide-redeploy-front",
    "native-guide-redeploy-redirect",
    "native-guide-redeploy-recover",
    "native-guide-redeploy-interrupt",
    "native-guide-redeploy-group",
    "native-guide-v12-loan",
    "native-guide-march-direct",
    "native-guide-v12-defended",
    "old-guide-fire-reload",
    "old-guide-fire-reserve",
    "old-guide-roles-armour",
    "old-guide-redeploy-division",
]
GATES = [
    "gates-A-assigned",
    "gates-B-assigned",
    "gates-A-unassigned",
    "gates-B-unassigned",
    "gates-A-stacked",
    "gates-B-stacked",
    "gates-A-selection",
    "gates-B-selection",
    "gates-A-redeploy",
    "gates-B-redeploy",
    "gates-wheelA",
    "gates-wheelB",
    "gates-italy",
]

if __name__ == "__main__":
    check_logs()
    check_scale()
    check_workers()
'@ | python -B -
```

</details>

<details>
<summary>Format the summary tables from the verified records</summary>

```powershell
@'
from pathlib import Path
import json
ev=Path("docs/evidence/combat-support-v2")
workers=json.loads((ev/'final-workers.json').read_text())
def ts(case, metric):
 return [max(t[metric][k] for t in case['timings'])/1e6 for k in ('median','p95','p99','maximum')]
def fmt(vals):
 return ' / '.join(f'{v:.4f}' for v in vals)
print('| Roster and orders | Units | Active / delivered | Active tick p50 / p95 / p99 / max (ms) | Active ticks/s | Peak MiB | Tick requests / MiB | Admission searches / nodes |')
print('| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |')
for k in ['base-roles','candidate-roles','base-mixed','candidate-mixed','base-mass','candidate-mass']+[f'{k}-{n}' for k in ['mixed','mass','combat','loans'] for n in [1000,5000,10000,20000]]:
 c=workers[k]; o=c['outcome']; times=c['timings']
 active=times[0]['active_tick_ns']['samples']
 rate=min(t['active_ticks_per_second'] for t in times)
 mem=c['memory']['peak_working_set_bytes']/2**20
 if 'allocation' in c:
  calls,sz=c['allocation']['calls_and_requested_bytes_ticks']
  allocation=f'{calls:,} / {sz/2**20:.1f}'
  name='V2 '+k.split('-')[0]
 else:
  what,order=k.split('-')
  name=('Baseline' if what=='base' else 'Branch')+(' six roles' if order=='roles' else ' V18 '+order)
 assert o['tick_searches']==o['tick_nodes']==0
 print(f"| {name} | {c['units']:,} | {active}/{o['ticks_delivered']} | {fmt(ts(c,'active_tick_ns'))} | {rate:.1f} | {mem:.1f} | {allocation if 'allocation' in c else '-'} | {o['admission_searches']:,} / {o['admission_nodes']:,} |")
'@ | python -B -
@'
from pathlib import Path
import json
ev=Path("docs/evidence/combat-support-v2")
matrix=json.loads((ev/'native.json').read_text())
def fmt(vals):
 return ' / '.join(f'{v:.2f}' for v in vals.values())
print('| Roster | Units | Regional | Operational | Tactical | Crowded | Wheel | Moving | Combat | Peak MiB |')
print('| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |')
phases=['strategic','operational','tactical','crowded','wheel','movement.active','combat']
for label,title in [('oldmix','Baseline roles'),('mix','Branch roles'),('oldguns','Baseline V18'),('guns','Branch V18'),('support','V2')]:
 for n,item in matrix[label].items():
  if n!='20000' and label!='support': continue
  print(f"| {title} | {int(n):,} | "+' | '.join(f"{item['phases'][p]['fps']:.1f}" for p in phases)+f" | {item['peak_sampled_MiB']:.1f} |")
print()
print('| 20,000 units | Phase | Frames | Frame p50 / p95 / p99 / max (ms) | Simulation sample p50 / p95 / p99 / max (ms) |')
print('| --- | --- | ---: | ---: | ---: |')
for label,title in [('oldmix','Baseline roles'),('mix','Branch roles'),('oldguns','Baseline V18'),('guns','Branch V18'),('support','V2')]:
 for p in (phases if label=='support' else ['wheel','movement.active','combat']):
  f=matrix[label]['20000']['phases'][p]
  print(f"| {title} | {p} | {f['samples']} | {fmt(f['frame_ms'])} | {fmt(f['tick_ms']) or '-'} |")
'@ | python -B -
```

</details>
