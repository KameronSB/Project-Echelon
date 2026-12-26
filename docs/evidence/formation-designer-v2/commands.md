# Project Echelon · V2 verification commands

Run from the repository root in Windows PowerShell. These are the recorded
commands and inputs, grouped by purpose. Run each block in a fresh shell
with the common environment below. Native tests need a renderer and the
[installed V3 package](../../northern-italy-v3-package.md). Paths to the
previously generated V18–V21 saves, tactical checkpoints and V1.1 binaries
are specific to this checkout. Older binaries and saves are required for
the cross-build comparisons. No test regenerated terrain or used a player's
save directory. The publication base was verified before creating the
branch. The detached worktrees were used only during development.

## Common environment

```powershell
$root='E:\Project-Echelon\target\fd2'
New-Item -ItemType Directory -Force -Path "$root/isolated" | Out-Null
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
$env:ECH_ARTILLERY_V18_SAMPLE="E:/Project-Echelon/target/csv2/isolated/old-guide-fire-reload-saves/Artillery continuation.echsave"
$env:ECH_SUPPORT_V19_SAMPLE="E:/Project-Echelon/target/csv2/isolated/native-guide-support-reload-saves/Specialist continuation.echsave"
$env:ECH_DESIGNER_V20_SAMPLE="E:/Project-Echelon/target/fd1/isolated/native-guide-design-reload-saves/Formation library.echsave"
$env:ECH_DESIGNER_V21_SAMPLE="E:/Project-Echelon/target/ux11/isolated/accept-guide-ux-reload-saves/Formation library.echsave"
```

## Workspace

The default Cargo configuration used the temporary build directory above.
The script locates all 41 included Rust files for direct rustfmt checks.


```powershell
cargo fmt --all
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
$checks = @()
function Invoke-CargoCheck([string]$file,[string[]]$arguments){
    & cargo @arguments *> "$root/$file.log"
    $result=$LASTEXITCODE
    "$file $result" | Tee-Object -FilePath "$root/verified-codes.txt" -Append
    if($result -ne 0) {exit $result}
}
Invoke-CargoCheck final-check @('check','--workspace','--all-targets')
Invoke-CargoCheck final-clippy @('clippy','--workspace','--all-targets','--all-features','--','-D','warnings')
Invoke-CargoCheck final-tests @('test','--workspace','--all-targets')
Invoke-CargoCheck final-macro @('test','-p','ech_app','macro','--','--nocapture')
Invoke-CargoCheck final-overview @('test','-p','ech_app','overview','--','--nocapture')
Invoke-CargoCheck final-app-opt @('test','-p','ech_app','--all-targets','--','--ignored','--test-threads=1','--skip','_worker','--skip','retained_panel_measurement')
Invoke-CargoCheck final-mapgen @('run','-p','ech_mapgen')
Invoke-CargoCheck final-replay @('test','-p','ech_sim','--test','equipment_replay','--test','equipment_openings','--test','formation_designer_combat','--test','formation_designer_replay','--test','formation_designer_doctrine','--test','combat_support_replay','--','--include-ignored','--nocapture')
```

## Release and opt-in runs

The release workspace build and non-app opt-in tests used a dedicated
target to avoid touching another running client. Filtered helper processes
are invoked by their parent tests. Historical fixture generation is
excluded. The retained worker and targeted measurements run separately.


```powershell
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/fd2-opt.log"
"result $LASTEXITCODE"
if ($LASTEXITCODE) {throw "fd2-opt failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/fd2-transport.log"
"result $LASTEXITCODE"
if ($LASTEXITCODE) {throw "fd2-transport failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/fd2-corridor.log"
"result $LASTEXITCODE"
if ($LASTEXITCODE) {throw "fd2-corridor failed"}

exit 0
```


```powershell
cargo build --release --workspace --offline --locked --target-dir target/pca/profile-build -j4 *> "$root/release-accepted.log"
Get-Content "$root/release-accepted.log" -Tail 16
if($LASTEXITCODE){exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/accepted.exe" -ErrorAction Stop
```


```powershell
cargo build -p ech_app --locked --offline *> "$root/next3-client.log"
Get-Content "$root/next3-client.log" -Tail 29
if ($LASTEXITCODE){exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/next3.exe" -ErrorAction Stop
```

## Replays, retained UI and large movement

The baseline executable was checked against its previously recorded SHA-256.
The profiling script builds the timing worker, creates a separate counter
in a temporary source copy and checks that both exercised the same cases.
The direct rustc counter emitted unused probe warnings in the disposable
test build. Workspace strict Clippy passed.


```powershell
$ref=Get-Content docs/evidence/production-formation-ux-v1-1/observations.json -Raw | ConvertFrom-Json
if ((Get-FileHash target/ux11/accepted.exe).Hash -ne $ref.executable_sha256.accepted){throw 'Mismatched executable'}
Copy-Item -LiteralPath target/ux11/accepted.exe -Destination "$root/base-app.exe" -ErrorAction Stop
foreach ($item in 'move','replay') {
 Copy-Item -LiteralPath "target/ux11/candidate-$item.exe" -Destination "$root/base-$item.exe" -ErrorAction Stop
}
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/prior-replay"
if($LASTEXITCODE){exit 1}
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/prior.echsave" "--output=$root/prior.json" *> "$root/prior-player.log"
if ($LASTEXITCODE) {exit 1}
```


```powershell
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release *> "$root/release-workers.log"
if ($LASTEXITCODE) {Get-Content "$root/release-workers.log" -Tail 22;exit 1}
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
python -B -c "import json;from pathlib import Path;p=Path('target/fd2');a,b=[json.loads((p/(s+'.json')).read_text(encoding='utf-8-sig')) for s in ['prior','legacy']];print(type(a),list(a.keys()) if type(a)==dict else len(a));print([k for k in a if a[k]!=b[k]][:12] if type(a)==dict else 'sequence')"
foreach ($count in 2000) {
 foreach ($case in 'mixed','combat','shortage','burst') {
    & "$root/candidate-move.exe" "--divisions=$count" --ticks=280 --repeats=1 "--strategic=$case" --support --templates --equipment "--output=$root/final-$case-$count.json" > "$root/final-$case-$count.log"
    if ($LASTEXITCODE){throw "$count $case"}
    "Checked $count $case"
 }
}
```


```powershell
python -B tools/measure_retained_ux.py $release docs/evidence/formation-designer-v2/retained-after.json *> "$root/retained.log"
Get-Content "$root/retained.log" -Tail 27
exit $LASTEXITCODE
```

## Native pointer runs

The two debug reruns below repeat the interrupted allocation and Brigade
captures. An earlier cargo-run capture stopped before the final screenshot.
Acceptance requires the observed completion text and the rendered output.
The wheel-only plugin is enabled in debug builds. Two release launches
without that plugin were closed before these debug checks. Set the root
back to the common environment before the next block.


```powershell
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_GUIDED_CAPTURE="$root/cargo-run-confirmed"
$env:ECH_GUIDED_LESSON="design-v2-live"
$env:ECH_SAVE_DIRECTORY="$root/isolated/cargo-run-confirmed-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/cargo-run-confirmed-prefs"
$env:ECH_HELP_AUDIT='1'
cargo run -p ech_app *> "$root/cargo-run.log"
if ($LASTEXITCODE){Get-Content "$root/cargo-run.log" -Tail 10;exit 1}
Get-Content "$root/cargo-run.log" -Tail 5
if (!(Select-String -Path "$root/cargo-run.log" -Pattern "design-v2-live smoke PASS" -Quiet)){throw "Incomplete native run"}
```


```powershell
$fd=$root
$root="$env:TEMP\ech-design-v2-50d41ca9"
New-Item -ItemType Directory -Force -Path "$root/isolated"|Out-Null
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
        $parameters=@{FilePath="$fd/${binary}.exe";WindowStyle="Hidden";RedirectStandardOutput="$root/$name.out";RedirectStandardError="$root/$name.log";PassThru=$true}
        if ($args2.Length) { $parameters.ArgumentList=$args2 }
        $p=Start-Process @parameters
        $peak=0
        $deadline=[DateTime]::UtcNow.AddSeconds(180)
        while (!$p.WaitForExit(200)) {
           if ([DateTime]::UtcNow -gt $deadline){throw "Trial $name still running after 180s"}
           $p.Refresh()
           $peak=[Math]::Max([long]$peak,$p.WorkingSet64)
        }
        Set-Content "$root/$name.rss" $peak -Encoding ascii
        $p.WaitForExit()
        "$name exited $($p.ExitCode)"
        Get-Content "$root/$name.log" -Tail 3
    }
}


$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/reg-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'reg' @('guide-design-regiment','guide-design-division','guide-design-guns','guide-design-compare','guide-design-allocation','guide-design-brigade','guide-design-reload','guide-design-fire','guide-design-halt','guide-design-marker','guide-ux-library','guide-ux-infantry','guide-ux-guns','guide-ux-support','guide-ux-brigade','guide-ux-reload','guide-ux-orders','guide-ux-country-b','guide-industry-company','guide-roles-transfer','guide-march-direct','guide-redeploy-division')
$env:ECH_UX_WIDTH='2560'
$env:ECH_UX_SCALE='1.25'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/w2560-1.25-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'w2560-1.25' @('guide-design-v2-live','guide-design-v2-artillery','guide-design-v2-size','guide-design-v2-mortars','guide-design-v2-legacy')
$env:ECH_UX_WIDTH='2560'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/w2560-1-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'w2560-1' @('guide-design-v2-live','guide-design-v2-artillery','guide-design-v2-size','guide-design-v2-mortars','guide-design-v2-legacy')
$env:ECH_UX_WIDTH='1280'
$env:ECH_UX_SCALE='1.25'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/w1280-1.25-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'w1280-1.25' @('guide-design-v2-live','guide-design-v2-artillery','guide-design-v2-size','guide-design-v2-mortars','guide-design-v2-legacy')
$env:ECH_UX_WIDTH='1280'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/w1280-1-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'w1280-1' @('guide-design-v2-live','guide-design-v2-artillery','guide-design-v2-size','guide-design-v2-mortars','guide-design-v2-legacy')
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1.25'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/w1920-1.25-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'w1920-1.25' @('guide-design-v2-live','guide-design-v2-artillery','guide-design-v2-size','guide-design-v2-mortars','guide-design-v2-legacy')

$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/accept-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'accepted' 'accept' @('guide-design-v2-three','guide-design-v2-five','guide-design-v2-limit','guide-design-v2-roles','guide-design-v2-standalone','guide-design-v2-reinforce','guide-design-v2-nested','guide-design-v2-artillery','guide-design-v2-mortars','guide-design-v2-size','guide-design-v2-live','guide-design-v2-legacy')
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/zoom-prefs"
$env:ECH_UX_METRICS=$null
Invoke-PresentationTrials 'next3' 'zoom' @('wheelA','wheelB')
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/reg-prefs"
Invoke-PresentationTrials 'next3' 'reg' @('guide-design-allocation','guide-design-brigade')
```

## Rendered performance

The paired script used the two listed cargo IDs only after confirming
they were the unchanged, idle launchers of the existing game. Do not reuse
those process IDs on a different run. Omit the exemptions on an idle machine.
Both clients use the same installed map. The final frame sample uses a new
PowerShell session with the common environment, the temporary capture root
and the native helper above.


```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(20)
    while ((Get-Process cargo,rustc,next3,review-client,zoom-client,accepted,candidate-app,debug-client,candidate-move,formation_movement_benchmark,base-move,counter -ErrorAction SilentlyContinue | Where-Object {$_.Id -notin 22756,33960}) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(22756,33960)
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}

$env:ECH_SCALE_REDEPLOY='1'
$env:ECH_SCALE_SUPPORT='1'
Invoke-ScaleTrial base-app baseline @(20000)
Invoke-ScaleTrial accepted candidate @(20000)
Invoke-ScaleTrial accepted second-new @(20000)
Invoke-ScaleTrial base-app second-old @(20000)
```


```powershell
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/profile-prefs"
$env:ECH_UX_METRICS='1'
Invoke-PresentationTrials 'accepted' 'profile' @('guide-design-v2-artillery')
```

## Lossless screenshots and record verification

This converts the rendered RGB frames directly to PNG, without annotations
or cropping. The verifier reads the raw logs, screen sizes, CPU measurements,
timing CSVs and digests and regenerates observations.json.


```powershell
$fd=$root
$root="$env:TEMP\ech-design-v2-50d41ca9"
New-Item -ItemType Directory -Force -Path "$root/isolated"|Out-Null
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

Convert-RenderCapture "$root/accept-guide-design-v2-legacy/stage-1.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/library.png"
Convert-RenderCapture "$root/accept-guide-design-v2-artillery/stage-21.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/artillery.png"
Convert-RenderCapture "$root/accept-guide-design-v2-roles/stage-5.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/roles.png"
Convert-RenderCapture "$root/accept-guide-design-v2-nested/stage-17.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/nested.png"
Convert-RenderCapture "$root/accept-guide-design-v2-mortars/stage-12.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/mortars.png"
Convert-RenderCapture "$root/accept-guide-design-v2-live/stage-8.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/march.png"
Convert-RenderCapture "$root/accept-guide-design-v2-legacy/stage-3.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/legacy.png"
Convert-RenderCapture "$root/accept-guide-design-v2-five/stage-2.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/staff.png"
Convert-RenderCapture "$root/accept-guide-design-v2-limit/stage-18.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/limit.png"
Convert-RenderCapture "$root/accept-guide-design-v2-reinforce/stage-15.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/reinforced.png"
Convert-RenderCapture "$root/w1280-1.25-guide-design-v2-artillery/stage-21.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/artillery-720-125.png"
Convert-RenderCapture "$root/w2560-1.25-guide-design-v2-size/stage-8.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/costs-1440.png"
Convert-RenderCapture "$root/w1280-1-guide-design-v2-live/stage-7.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/live-720.png"
Convert-RenderCapture "$root/w2560-1-guide-design-v2-mortars/stage-12.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/replacements-1440.png"
Convert-RenderCapture "$root/w1920-1.25-guide-design-v2-artillery/stage-3.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v2/choices-1080-125.png"
```


```powershell
python -B docs/evidence/formation-designer-v2/verify.py
git diff --check
```
