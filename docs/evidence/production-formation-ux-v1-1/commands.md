# Project Echelon · Verification commands

Run from the repository root on Windows. These are the PowerShell commands for the recorded build and checks, grouped by purpose with repeated helpers shown once. Each group used a fresh process with the shared environment. The workspace has local V3 assets, legacy checkpoints and the previously measured Equipment Production executables and captures. These machine-local inputs are outside Git. For another host, supply equivalent files and use new output folders. The old binary hashes guard against inadvertently benchmarking a different baseline.

## Setup

The remote was checked again before branching. The branch began at e9595e0, with 9d92a00 already integrated. The second block records the one-time setup on the original clean checkout.

```powershell
$root='E:\Project-Echelon\target\ux11'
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
```

```powershell
if ((git rev-parse origin/main) -ne 'e9595e0a87086f92121dc4ef787438080c2556e2' -or (git status --porcelain)) {throw 'Recheck base'}
git switch --no-track -c Production-Formation-UX-V1.1 origin/main
if ($LASTEXITCODE) {exit 1}
New-Item -ItemType Directory -Path "$root/isolated" -Force|Out-Null
foreach ($name in 'a','b','c','d') {
 git worktree add --detach --quiet "$root/$name" origin/main
 if($LASTEXITCODE){exit 1}
}
git status --short --branch
```

## Workspace

The following commands passed. The Rust formatter also checked 41 included sources directly. Workspace tests passed 2,152 with 194 ignored by default. The macro and overview filters passed 42 and 33 respectively with one ignored overview test. The explicit app opt-in run passed 36, the focused replay and combat run 12, the release non-app opt-in run 139, transport 14 and the corridor comparison one. Counts overlap. Each Cargo target counts once even when it spawns additional test processes. Performance workers, the retained measurement and historical fixture writers have separate entry points. No new historical fixtures were generated.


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
    "$file $result" | Tee-Object -FilePath "$root/ship-codes.txt" -Append
    if($result -ne 0) {exit $result}
}
Invoke-CargoCheck ship-check @('check','--workspace','--all-targets')
Invoke-CargoCheck ship-clippy @('clippy','--workspace','--all-targets','--all-features','--','-D','warnings')
Invoke-CargoCheck ship-tests @('test','--workspace','--all-targets')

Invoke-CargoCheck accepted-check @('check','--workspace','--all-targets')
Invoke-CargoCheck accepted-clippy @('clippy','--workspace','--all-targets','--all-features','--','-D','warnings')
Invoke-CargoCheck accepted-tests @('test','--workspace','--all-targets')
Invoke-CargoCheck accepted-macro @('test','-p','ech_app','macro','--','--nocapture')
Invoke-CargoCheck accepted-overview @('test','-p','ech_app','overview','--','--nocapture')
Invoke-CargoCheck accepted-app-opt @('test','-p','ech_app','--all-targets','--','--ignored','--test-threads=1','--skip','_worker','--skip','retained_panel_measurement')
Invoke-CargoCheck final-mapgen @('run','-p','ech_mapgen')
Invoke-CargoCheck final-replay @('test','-p','ech_sim','--test','equipment_replay','--test','equipment_openings','--test','formation_designer_combat','--test','formation_designer_replay','--test','combat_support_replay','--','--include-ignored','--nocapture')
```


```powershell
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/v21-opt.log"
"result $LASTEXITCODE"
if ($LASTEXITCODE) {throw "v21-opt failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/v21-transport.log"
"result $LASTEXITCODE"
if ($LASTEXITCODE) {throw "v21-transport failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/v21-corridor.log"
"result $LASTEXITCODE"
if ($LASTEXITCODE) {throw "v21-corridor failed"}

exit 0
```

The initial shell treated a Cargo lock wait on stderr as an error. The repeated release sequence above checked native exit codes and returned three zeros. The optional corridor experiment reproduces different routes and a missed gap for restricted searches. No corridor shortcut was enabled. The map generator printed its help without generating assets. The following debug launch completed the factory lesson during integration.


```powershell
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_GUIDED_CAPTURE="$root/cargo-run"
$env:ECH_GUIDED_LESSON="ux-factories"
$env:ECH_SAVE_DIRECTORY="$root/isolated/cargo-run-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/cargo-run-prefs"
$env:ECH_HELP_AUDIT='1'
cargo run -p ech_app *> "$root/cargo-run.log"
if ($LASTEXITCODE){Get-Content "$root/cargo-run.log" -Tail 10;exit 1}
Get-Content "$root/cargo-run.log" -Tail 5
```

## Isolated component checks

The component worktrees shared the existing dependency cache. A and C used the first check during handoff. B ran the two focused checks. The component builds saw unused items before their consumers were integrated. The final workspace Clippy run was warning free. D's optimized tests and counter method are in [retained UI](retained-ui.md). The baseline measurement ran in worktree d. The after measurement used the integrated plugins before final keyboard, label and guide refinements.

```powershell
cargo check -p ech_app --all-targets -j3 --offline --target-dir "$env:TEMP\Project-Echelon-build\4d9d9284590d"
cargo test -p ech_app -j2 --target-dir E:/Project-Echelon/target/afs1/dbuild designer::tests -- --nocapture
cargo clippy -p ech_app --all-targets --all-features -j2 --target-dir E:/Project-Echelon/target/afs1/dbuild -- -D warnings
```


```powershell
python tools/measure_retained_ux.py E:/Project-Echelon/target/pca/profile-build docs/evidence/production-formation-ux-v1-1/retained-before.json
```


```powershell
Copy-Item "$root/d/docs/evidence/production-formation-ux-v1-1/retained-before.json" 'docs/evidence/production-formation-ux-v1-1/retained-before.json'
python -B tools/measure_retained_ux.py $release docs/evidence/production-formation-ux-v1-1/retained-after.json *> "$root/retained.log"
Get-Content "$root/retained.log" -Tail 25
exit $LASTEXITCODE
```

## Baseline and cross-version checks

The earlier three programs were checked against the published hashes. The new workers passed the old-checkpoint and trace comparisons. Four 20,000-unit cases also matched all prior non-timing fields in the final verifier.

```powershell
$ref=Get-Content docs/evidence/equipment-production-v1/observations.json -Raw | ConvertFrom-Json
foreach ($item in 'app','move','replay') {
 $which="candidate-$item"
 $source="target/ep1/$which.exe"
 if ((Get-FileHash $source).Hash -ne $ref.executable_sha256.$which){throw 'Mismatched executable'}
 Copy-Item -LiteralPath $source -Destination "$root/base-$item.exe" -ErrorAction Stop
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
python -B -c "import json;from pathlib import Path;p=Path('target/ux11');a,b=[json.loads((p/(s+'.json')).read_text(encoding='utf-8-sig')) for s in ['prior','legacy']];print(type(a),list(a.keys()) if type(a)==dict else len(a));print([k for k in a if a[k]!=b[k]][:12] if type(a)==dict else 'sequence')"
foreach ($count in 2000) {
 foreach ($case in 'mixed','combat','shortage','burst') {
    & "$root/candidate-move.exe" "--divisions=$count" --ticks=280 --repeats=1 "--strategic=$case" --support --templates --equipment "--output=$root/final-$case-$count.json" > "$root/final-$case-$count.log"
    if ($LASTEXITCODE){throw "$count $case"}
    "Checked $count $case"
 }
}
```

## Native client

The review executable records the first wide set of lessons and the independent visual review. The second build includes the subsequent fixes. To repeat the workflow from the final tree, build both executable names from that tree. The historical hashes will differ. A separate debug executable handles the wheel probe. The first attempt to request wheel capture on release opened normal isolated clients, which were stopped. The commands below use only the corrected debug path.

```powershell
cargo build --release --workspace --offline --locked --target-dir target/pca/profile-build -j4 *> "$root/release-final.log"
Get-Content "$root/release-final.log" -Tail 16
if($LASTEXITCODE){exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/review-client.exe" -ErrorAction Stop
cargo build --release --workspace --offline --locked --target-dir target/pca/profile-build -j4 *> "$root/release-accepted.log"
Get-Content "$root/release-accepted.log" -Tail 16
if($LASTEXITCODE){exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/accepted.exe" -ErrorAction Stop
```

Use the function below in each native shell. The limiter in the review run checked free space before each lesson. The pass condition comes from the observations, completion image and smoke marker in each log. A process launch alone cannot satisfy it.

```powershell
function Invoke-PresentationTrials($binary, $prefix, $cases) {
    $env:ECH_HELP_AUDIT='1'

    foreach ($case in $cases) {
        $name="$prefix-$case"
        if([IO.DriveInfo]::new('E').AvailableFreeSpace -lt 650MB){throw "Storage reserve reached before $name"}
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
```


```powershell
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/native-prefs"
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
Invoke-PresentationTrials 'review-client' 'native' @('guide-ux-production','guide-ux-factories','guide-ux-switch','guide-ux-shortage','guide-ux-library','guide-ux-infantry','guide-ux-guns','guide-ux-support','guide-ux-brigade','guide-ux-reload','guide-ux-orders','guide-ux-country-b','guide-industry-line','guide-industry-factories','guide-industry-switch','guide-industry-steel','guide-industry-guns','guide-industry-infantry','guide-industry-army','guide-industry-company','guide-industry-ai','guide-industry-reload','guide-design-regiment','guide-design-division','guide-design-guns','guide-design-compare','guide-design-allocation','guide-design-brigade','guide-design-reload','guide-design-fire','guide-design-halt','guide-design-marker','guide-roles-transfer','guide-v12-loan','guide-march-direct','guide-redeploy-division')
foreach ($width in 1280,1920,2560) {
 foreach ($scale in '1','1.25'){
  if ($width -eq 1920 -and $scale -eq '1') {continue}
  $env:ECH_UX_WIDTH="$width"
  $env:ECH_UX_SCALE=$scale
  Invoke-PresentationTrials 'review-client' "w$width-$scale" @('guide-ux-factories','guide-ux-guns','guide-ux-reload')
 }
}
```


```powershell
cargo build --locked --offline -p ech_app *> "$root/zoom-client.log"
Get-Content "$root/zoom-client.log" -Tail 35
if($LASTEXITCODE){exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/zoom-client.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/zoom-prefs"
Invoke-PresentationTrials zoom-client zoom @('wheelA','wheelB')
```


```powershell
$limit=[DateTime]::UtcNow.AddMinutes(18)
while(!(Test-Path "$root/accepted.exe") -and [DateTime]::UtcNow -lt $limit){Start-Sleep -Seconds 5}
if(!(Test-Path "$root/accepted.exe")){throw 'Release client missing'}
if ((Get-FileHash "$root/accepted.exe").Hash -ne (Get-FileHash "$release/release/ech_app.exe").Hash){throw 'Binary mismatch'}
$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/accepted-prefs"
Invoke-PresentationTrials 'accepted' 'accept' @('guide-ux-production','guide-ux-factories','guide-ux-switch','guide-ux-shortage','guide-ux-library','guide-ux-infantry','guide-ux-guns','guide-ux-support','guide-ux-brigade','guide-ux-reload','guide-ux-orders','guide-ux-country-b','guide-design-halt','guide-design-fire','guide-design-marker')

$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/confirm-prefs"
foreach ($width in 1280,1920,2560) {
 foreach ($scale in '1','1.25'){
  if ($width -eq 1920 -and $scale -eq '1') {continue}
  if([IO.DriveInfo]::new("E").AvailableFreeSpace -lt 1200MB){throw "Reserve"}
  $env:ECH_UX_WIDTH="$width"
  $env:ECH_UX_SCALE=$scale
  Invoke-PresentationTrials 'accepted' "confirm$width-$scale" @('guide-ux-factories','guide-ux-guns','guide-ux-reload')
 }
}
```

## Frame profiling

Both rendered movement runs reported empty co-resident game and idle launcher lists. A single run per executable supports a workload comparison. The guide samples were taken afterwards.

```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(20)
    while ((Get-Process cargo,rustc,review-client,zoom-client,accepted,candidate-app,debug-client,candidate-move,formation_movement_benchmark,base-move,counter -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame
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

$env:ECH_UX_WIDTH='1920'
$env:ECH_UX_SCALE='1'
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/profile-prefs"
$env:ECH_UX_METRICS='1'
Invoke-PresentationTrials 'accepted' 'profile' @('guide-ux-factories','guide-ux-guns')
```

## Evidence

The [verifier](verify.py) checks the logs, final PPM headers, previous worker results, equal state, sample counts, map hash, work, views and timing records. It writes [observations.json](observations.json). The screenshots use the following direct RGB conversion. The remaining temporary intermediate stage captures can be discarded after review.

```powershell
python -B docs/evidence/production-formation-ux-v1-1/verify.py
if($LASTEXITCODE){exit 1}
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
Convert-RenderCapture "$root/../ep1/native-guide-industry-factories/stage-2.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/before-factories.png"
Convert-RenderCapture "$root/../ep1/native-guide-design-guns/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/before-guns.png"
Convert-RenderCapture "$root/../ep1/native-guide-design-reload/stage-9.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/before-library.png"
Get-FileHash "docs/evidence/equipment-production-v1/factories.png","docs/evidence/production-formation-ux-v1-1/before-factories.png"|Format-Table Hash

Convert-RenderCapture "$root/accept-guide-ux-factories/stage-2.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/factories.png"
Convert-RenderCapture "$root/accept-guide-ux-guns/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/guns.png"
Convert-RenderCapture "$root/accept-guide-ux-reload/stage-9.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/library.png"
Convert-RenderCapture "$root/accept-guide-ux-library/stage-0.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/strip.png"
Convert-RenderCapture "$root/accept-guide-ux-switch/stage-3.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/switch.png"
Convert-RenderCapture "$root/accept-guide-ux-shortage/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/steel.png"
Convert-RenderCapture "$root/accept-guide-ux-country-b/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/country-b.png"
Convert-RenderCapture "$root/accept-guide-ux-support/stage-8.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/support.png"
Convert-RenderCapture "$root/accept-guide-ux-brigade/stage-6.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/brigade.png"
Convert-RenderCapture "$root/accept-guide-ux-orders/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/orders.png"
Convert-RenderCapture "$root/accept-guide-ux-guns/01-choice.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/choice.png"
Convert-RenderCapture "$root/confirm1280-1.25-guide-ux-guns/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/guns-720-125.png"
Convert-RenderCapture "$root/confirm1280-1-guide-ux-factories/stage-2.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/factories-720.png"
Convert-RenderCapture "$root/confirm1920-1.25-guide-ux-reload/stage-9.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/library-1080-125.png"
Convert-RenderCapture "$root/confirm2560-1-guide-ux-factories/stage-2.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/factories-1440.png"
Convert-RenderCapture "$root/confirm2560-1.25-guide-ux-guns/05-complete.ppm" "E:/Project-Echelon/docs/evidence/production-formation-ux-v1-1/guns-1440-125.png"
```


```powershell
git diff --check e9595e0
git status --short --branch
```
