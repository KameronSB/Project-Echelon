# Equipment and Production V1 verification log

Commands were run in Windows PowerShell at the repository root on 25–26 December 2026. These are the build, test, measurement and capture commands, grouped by purpose. This is a record of one run. The branch creation, worktrees, launchers, archived executables, historical saves and installed terrain below refer to this machine. Use separate scratch paths for a repeat. No source map or player save was regenerated.

## Environment and origin



```powershell
$root='E:\Project-Echelon\target\ep1'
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

The four specialists and the integration scratch worktree began on the Designer development tree while its merge was pending. Only the merged main commit was used as the parent of the published branch.

```powershell
if((git rev-parse HEAD) -ne '90995aa680936b6ddbee1a4e39b1f08ce297a54d'){throw 'Unexpected source'}
foreach ($name in 'a','b','c','d','lead') {
 git worktree add --detach "$root/$name" 90995aa680936b6ddbee1a4e39b1f08ce297a54d
 if($LASTEXITCODE){exit 1}
}
New-Item -Path "$root/isolated" -ItemType Directory -Force|Out-Null
git status --short --branch
```



```powershell
git rev-parse HEAD
git switch --no-track -c Equipment-Production-V1 origin/main
git ls-remote origin refs/heads/main refs/heads/Equipment-Production-V1
git status --short --branch
```

## Baseline and isolated launcher

The initial captures used the archived release whose hashes were in the Designer acceptance record. The same launcher was used for subsequent guide and control runs. Its exit status alone is insufficient. Every client must log its own completion, checked by the [evidence reader](verify.py).

```powershell
$ref=Get-Content docs/evidence/formation-designer-v1/observations.json -Raw | ConvertFrom-Json
foreach ($item in 'app','move','replay') {
 $which=if ($item -eq 'app') {'review-client'} else {"candidate-$item"}
 $source="target/fd1/$which.exe"
 if ((Get-FileHash $source).Hash -ne $ref.executable_sha256.$which){throw 'Mismatched executable'}
 Copy-Item -LiteralPath $source -Destination "$root/base-$item.exe" -ErrorAction Stop
}
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/old-prefs"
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

Invoke-PresentationTrials 'base-app' 'old' @('guide-design-fire','guide-design-halt','guide-design-marker','guide-design-allocation','guide-design-reload','guide-support-reload','guide-fire-compare','guide-redeploy-division')
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/prior-replay"
if($LASTEXITCODE){exit 1}
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/prior.echsave" "--output=$root/prior.json" *> "$root/prior-player.log"
if ($LASTEXITCODE) {exit 1}
```

## Specialist checks

Focused checks ran on the corresponding detached snapshots. The integrated verification below supersedes the intermediate versions. The independent timing, counting, supply and replay commands are in [the worker record](headless.md).

```powershell
# A
cargo +1.98.0 fmt --all -- --check
cargo +1.98.0 clippy -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib --tests -- -D warnings
cargo +1.98.0 test -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib equipment -- --nocapture
cargo +1.98.0 test -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib artillery --quiet
cargo +1.98.0 test -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib combat_support --quiet
cargo +1.98.0 test -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib formation_templates --quiet
cargo +1.98.0 test -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib artillery -- --ignored
cargo +1.98.0 test -p ech_sim -j2 --offline --locked --target-dir E:/Project-Echelon/target/csv2/abuild --lib combat_support -- --ignored
# B
rustfmt --edition 2024 --check crates/ech_sim/src/production.rs
cargo clippy --offline --locked -j2 --target-dir E:/Project-Echelon/target/csv2/bbuild -p ech_sim --lib --tests -- -D warnings
cargo test --offline --locked -j2 --target-dir E:/Project-Echelon/target/csv2/bbuild -p ech_sim --lib production::
# C
cargo +1.98.0 clippy -p ech_app -j3 --offline --locked --target-dir E:/Project-Echelon/target/afs1/dbuild --tests --all-features --no-deps -- -D warnings
cargo test -p ech_app -j3 --offline --locked --target-dir E:/Project-Echelon/target/afs1/dbuild -- equipment_ strategic::tests strategic_resources::tests designer::tests dossier::tests --nocapture
cargo fmt -p ech_app -- --check
# D
cargo +1.98.0 test -p ech_app --bin ech_app --target-dir E:/Project-Echelon/target/afs1/dbuild -j2 --locked --offline -- micro_stack counter_access
rustfmt +1.98.0 --edition 2024 --check crates/ech_app/src/units/micro_stacks.rs
```

## Integration

Direct formatting checks discovered 41 included Rust files. The 1.98 formatter also removed trailing spaces from the merged presentation probe declaration. No logic changed there.

```powershell
cargo fmt --all
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
```



```powershell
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
cargo test -p ech_app --bin ech_app -- --include-ignored redeploy guided_ combat_support industry::tests equipment_ designer_ designer::tests battle_marker_precedes *> "$root/guided.log"
if ($LASTEXITCODE) {throw "guided failed"}
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker *> "$root/app-opt.log"
if ($LASTEXITCODE) {throw "app-opt failed"}
cargo run -p ech_mapgen *> "$root/mapgen.log"
if ($LASTEXITCODE) {throw "mapgen failed"}
cargo build --locked --offline -p ech_app *> "$root/debug.log"
if ($LASTEXITCODE) {throw "debug failed"}
cargo test -p ech_sim --test equipment_replay --test equipment_openings --test formation_designer_combat --test formation_designer_replay --test combat_support_replay -- --include-ignored --nocapture *> "$root/replay.log"
if ($LASTEXITCODE) {throw "replay failed"}
```



```powershell
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release *> "$root/release-workers.log"
if ($LASTEXITCODE) {Get-Content "$root/release-workers.log" -Tail 22;exit 1}
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/release-client.log"
if ($LASTEXITCODE) {Get-Content "$root/release-client.log" -Tail 28;exit 1}
Get-Content "$root/release-client.log" -Tail 5
```



```powershell
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/v21-opt.log"
if ($LASTEXITCODE) {throw "v21-opt failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/v21-transport.log"
if ($LASTEXITCODE) {throw "v21-transport failed"}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/v21-corridor.log"
if ($LASTEXITCODE) {throw "v21-corridor failed"}
```

The wide test logs include child-process summaries. Filters above skip separately invoked workers, historical save writers and measurement probes. The independent app run includes its ignored performance checks. The release transport and corridor checks ran explicitly. The four economy workloads were rerun on the integrated worker. Every non-timing field was compared with the independent measurements.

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
python -B -c "import json;from pathlib import Path;p=Path('target/ep1');a,b=[json.loads((p/(s+'.json')).read_text(encoding='utf-8-sig')) for s in ['prior','legacy']];print(type(a),list(a.keys()) if type(a)==dict else len(a));print([k for k in a if a[k]!=b[k]][:12] if type(a)==dict else 'sequence')"
foreach ($count in 100,500,1000,2000) {
 foreach ($case in 'mixed','combat','shortage','burst') {
    & "$root/candidate-move.exe" "--divisions=$count" --ticks=280 --repeats=1 "--strategic=$case" --support --templates --equipment "--output=$root/final-$case-$count.json" > "$root/final-$case-$count.log"
    if ($LASTEXITCODE){throw "$count $case"}
    "Checked $count $case"
 }
}
```

### Final process status

PowerShell reported a nonzero wrapper status on earlier redirected runs even after Cargo printed passing summaries. Each Cargo exit code was checked. The following repeat wrote explicit native exit codes. The last command terminates its own shell.

```powershell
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
    "$file $result" | Tee-Object -FilePath "$root/exit-codes.txt" -Append
    if($result -ne 0) {exit $result}
}
Invoke-CargoCheck final-check @('check','--workspace','--all-targets')
Invoke-CargoCheck final-clippy @('clippy','--workspace','--all-targets','--all-features','--','-D','warnings')
Invoke-CargoCheck final-tests @('test','--workspace','--all-targets')
Invoke-CargoCheck final-corridor @('test','--offline','--locked','--release','-p','ech_sim','--target-dir',$release,'--lib','redeployment_corridor_probe','--','--ignored','--nocapture','--test-threads=1')
Invoke-CargoCheck final-replay @('test','-p','ech_sim','--test','equipment_replay','--test','equipment_openings','--test','formation_designer_combat','--test','formation_designer_replay','--test','combat_support_replay','--','--include-ignored','--nocapture')
Invoke-CargoCheck final-release @('build','--release','--locked','--offline','-p','ech_app','--target-dir',$release)
Get-FileHash "$root/candidate-app.exe","$release/release/ech_app.exe" | Format-List Path,Hash
exit 0
```

## Native client and desktop

An early build failed the tooltip audit on empty disabled-control guidance. The initial layout checks were repeated with the audit enabled on the final build. The Division exercise initially exhausted the pointer limit, then passed with the same binary at tick 222 on its own. The rerun has a separate log.

```powershell
Copy-Item "$release/release/ech_app.exe" "$root/candidate-app.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/native-prefs"
Invoke-PresentationTrials 'candidate-app' 'native' @('guide-industry-line','guide-industry-factories','guide-industry-switch','guide-industry-steel','guide-industry-guns','guide-industry-infantry','guide-industry-army','guide-industry-company','guide-industry-ai','guide-industry-reload','guide-design-regiment','guide-design-division','guide-design-guns','guide-design-compare','guide-design-allocation','guide-design-brigade','guide-design-reload','guide-design-fire','guide-design-halt','guide-design-marker','guide-support-at','guide-support-armour','guide-support-aa','guide-support-division','guide-support-defence','guide-support-crossing','guide-support-loan','guide-support-reload','guide-support-transport','guide-fire-reserve','guide-fire-organisation','guide-fire-compare','guide-fire-classes','guide-fire-range','guide-fire-regiment','guide-fire-ammo','guide-fire-heavy','guide-fire-ai','guide-fire-reload','guide-roles-division','guide-roles-loan','guide-roles-transfer','guide-roles-transport','guide-roles-mobility','guide-roles-terrain','guide-roles-recon','guide-roles-armour','guide-redeploy-compare','guide-redeploy-division','guide-redeploy-army','guide-redeploy-front','guide-redeploy-redirect','guide-redeploy-recover','guide-redeploy-interrupt','guide-redeploy-group','guide-v12-loan','guide-march-direct','guide-v12-defended')
```



```powershell
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/recheck-prefs"
while((Get-Process candidate-app -ErrorAction SilentlyContinue) -or !(Test-Path "$root/native-guide-v12-defended.log")){Start-Sleep -Seconds 2}
Invoke-PresentationTrials 'candidate-app' 'recheck' @('guide-roles-division')
```



```powershell
Copy-Item "$build/debug/ech_app.exe" "$root/debug-client.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/gates-prefs"
Invoke-PresentationTrials 'debug-client' 'gates' @('A-assigned','B-assigned','A-unassigned','B-unassigned','A-stacked','B-stacked','A-selection','B-selection','A-redeploy','B-redeploy','wheelA','wheelB','italy')
```



```powershell
$env:ECH_SAVE_DIRECTORY="$root/isolated/cargo-run-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/cargo-run-prefs"
$env:ECH_GUIDED_CAPTURE="$root/cargo-run"
$env:ECH_GUIDED_LESSON="industry-line"
$env:ECH_HELP_AUDIT='1'
$job=Start-Process -FilePath cargo -ArgumentList 'run','-p','ech_app' -WindowStyle Hidden -RedirectStandardOutput "$root/cargo-run.out" -RedirectStandardError "$root/cargo-run.log" -Wait -PassThru
Get-Content "$root/cargo-run.log" -Tail 5
if (!(Select-String -Path "$root/cargo-run.log" -Pattern 'industry-line smoke PASS')){exit 1}
exit $job.ExitCode
```

The separate Windows app was opened with its own save and preference directories. The Windows pointer check was interrupted by detected user input. That session was left alone.

```powershell
$env:ECH_FRONTAGE_REVIEW='industry-factories'
$env:ECH_SAVE_DIRECTORY="$root/isolated/desktop-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/desktop-prefs"
Copy-Item -LiteralPath "$root/candidate-app.exe" -Destination "$root/industry-desktop.exe" -ErrorAction Stop
$p=Start-Process -FilePath "$root/industry-desktop.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -RedirectStandardError "$root/desktop.log" -RedirectStandardOutput "$root/desktop.out" -PassThru
$p.Id
Start-Sleep -Seconds 5
Get-Content "$root/desktop.log" -Tail 2
```

## Rendered measurements

The initial baseline was collected before the release candidate. A repeat of each size was recorded after integration. Each trial used the same archived or candidate executable, map and script. Timings are observations of this shared Windows host.

```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(20)
    while ((Get-Process cargo,rustc,candidate-app,debug-client,candidate-move,formation_movement_benchmark,base-move,counter -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}

$env:ECH_SCALE_REDEPLOY='1'
$env:ECH_SCALE_SUPPORT='1'
Invoke-ScaleTrial base-app oldsupport @(20000,1000,5000,10000)
```



```powershell
Invoke-ScaleTrial candidate-app support @(20000,1000,5000,10000)
Invoke-ScaleTrial base-app oldrepeat @(1000,5000,10000,20000)
Invoke-ScaleTrial candidate-app repeat @(1000,5000,10000,20000)
```

## Screenshots and evidence

The following conversion keeps the original pixel dimensions and all RGB data. The reader checks the archived and current traces, observed guide stages, client completions, tested scales, factory and physical outcomes and finite simulation work.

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
Convert-RenderCapture "$root/native-guide-industry-line/01-choice.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/choice.png"
Convert-RenderCapture "$root/native-guide-industry-line/stage-2.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/line.png"
Convert-RenderCapture "$root/native-guide-industry-factories/stage-2.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/factories.png"
Convert-RenderCapture "$root/native-guide-industry-switch/stage-3.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/switch.png"
Convert-RenderCapture "$root/native-guide-industry-steel/05-complete.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/steel.png"
Convert-RenderCapture "$root/native-guide-industry-guns/05-complete.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/guns.png"
Convert-RenderCapture "$root/native-guide-industry-infantry/05-complete.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/infantry.png"
Convert-RenderCapture "$root/native-guide-industry-army/stage-1.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/army.png"
Convert-RenderCapture "$root/native-guide-industry-company/05-complete.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/company.png"
Convert-RenderCapture "$root/native-guide-industry-ai/stage-1.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/ai.png"
Convert-RenderCapture "$root/native-guide-industry-reload/05-complete.ppm" "E:/Project-Echelon/docs/evidence/equipment-production-v1/reload.png"
```



```powershell
python -B docs/evidence/equipment-production-v1/verify.py
git diff --check
git diff --cached --check
git status --short --branch
```
