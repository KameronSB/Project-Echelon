# Project Echelon · Strategic Redeployment V1 commands

These PowerShell commands reproduce the acceptance runs on the Windows
checkout. Paths below are local inputs. Use a fresh output directory on
another run. The V3 installation and historical saves are external fixtures.
No generated map, personal save, binary or preferences file belongs in Git.
Repeated invocations with the same arguments are listed once.

## Environment and base

From the repository root, verify the remote and current main before the
first build. The reference was `e779fc1e01705cb951b206274674f7f5a7ca58be`.
The four specialist worktrees used this base in detached mode.


```powershell
git status --short --branch
git remote -v
git rev-parse HEAD
git ls-remote origin refs/heads/main
git switch -c Strategic-Redeployment-V1
$root='E:\Project-Echelon\target\srv1'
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

The development target comes from the local Cargo configuration. Build
the following reference binaries on the unmodified base. The examples
were copied before the integrated release builds reused the target.


```powershell
cargo build --locked --offline -p ech_app
Copy-Item "$build/debug/ech_app.exe" "$root/base-debug.exe"
cargo build --release --locked --offline -p ech_app --target-dir $release
Copy-Item "$release/release/ech_app.exe" "$root/base-app.exe"
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release
if ($LASTEXITCODE -ne 0) { exit 1 }
Copy-Item "$release/release/examples/formation_movement_benchmark.exe" "$root/base-move.exe"
Copy-Item "$release/release/examples/v3_playable_benchmark.exe" "$root/base-replay.exe"

cargo test -p ech_app --bin ech_app -- --include-ignored windows_coalesced stack_ parent_ tooltip overview_wheel player_order_ guided_
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/manual.echsave" "--output=$root/base-100.json"
if ($LASTEXITCODE) {exit 1}
& "$root/base-move.exe" --player --divisions=100 --shared-choke --ticks=400 --repeats=1 "--output=$root/base-choke.json"
foreach ($n in 500,1000,2000) {& "$root/base-move.exe" --player --divisions=200 "--total-divisions=$n" --repeats=1 "--output=$root/base-$n.json"; if ($LASTEXITCODE) {exit 1}}
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/base-replay"
```

## Integrated builds and tests

Run from the development branch after integration. All commands below
passed after the compact toolbar and unsupported-version test corrections.
The release application inherits the same 31 release-only warnings as
the baseline. The workspace Clippy command treats warnings as errors.


```powershell
cargo fmt --all
if ($LASTEXITCODE) {exit 1}
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
cargo check --workspace --all-targets *> "$root/check.log"
if ($LASTEXITCODE) {Get-Content "$root/check.log" -Tail 60;exit 1}
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy.log"
if ($LASTEXITCODE) {Get-Content "$root/clippy.log" -Tail 80; exit 1}
cargo build --locked --offline -p ech_app *> "$root/game.log"
if ($LASTEXITCODE) {Get-Content "$root/game.log" -Tail 60; exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/gate.exe"
Get-Content "$root/game.log" -Tail 3
cargo test --workspace --all-targets *> "$root/workspace.log"
if ($LASTEXITCODE) {Get-Content "$root/workspace.log" -Tail 60; exit 1}
cargo test -p ech_app macro -- --nocapture *> "$root/macro.log"
if ($LASTEXITCODE) {Get-Content "$root/macro.log" -Tail 30; exit 1}
cargo test -p ech_app overview -- --nocapture *> "$root/overview.log"
if ($LASTEXITCODE) {Get-Content "$root/overview.log" -Tail 30; exit 1}
cargo test -p ech_app --bin ech_app -- --include-ignored redeploy guided_ *> "$root/guided-final.log"
if ($LASTEXITCODE) {Get-Content "$root/guided-final.log" -Tail 32;exit 1}
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker *> "$root/app-opt.log"
if ($LASTEXITCODE) {Get-Content "$root/app-opt.log" -Tail 42;exit 1}
cargo run -p ech_mapgen *> "$root/mapgen.log"
Get-Content "$root/mapgen.log" -Tail 6;exit $LASTEXITCODE
```

The following additional filters and release gates passed. The existing
release opt-in filter excludes worker-only entry points, historical fixture
generation and unrelated timing tests. Their parent tests launch workers.


```powershell
cargo test -p ech_sim --lib player_order_ -- --include-ignored --nocapture *> "$root/players.log"
if ($LASTEXITCODE) {Get-Content "$root/players.log" -Tail 12;exit 1}
cargo test -p ech_sim --test tactical_advance_authority -- --ignored --nocapture --test-threads=1 --skip _worker *> "$root/advance.log"
if ($LASTEXITCODE) {Get-Content "$root/advance.log" -Tail 12;exit 1}
cargo test -p ech_app --bin ech_app -- --include-ignored windows_coalesced stack_ parent_ tooltip overview_wheel player_order_ guided_ *> "$root/parity.log"
if ($LASTEXITCODE) {Get-Content "$root/parity.log" -Tail 12;exit 1}
Get-Content "$root/players.log","$root/advance.log","$root/parity.log" | Select-String "^test result"
python -B -m unittest discover -s tools -p test_analyse_scalability.py -v
$env:CARGO_BUILD_JOBS='4'
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/nonapp-opt.log"
if ($LASTEXITCODE) {Get-Content "$root/nonapp-opt.log" -Tail 50;exit 1}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/transport.log"
if ($LASTEXITCODE) {Get-Content "$root/transport.log" -Tail 55;exit 1}
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/corridor.log"
Get-Content "$root/corridor.log" -Tail 20;exit $LASTEXITCODE
```

## Persistence and full-roster profiles

The pre-change checkpoint is loaded by the candidate. Compare the
authority files from two 600-tick repetitions in each mode. The release
worker also checks equality with an untimed physical reference. The
first series overlapped development builds. The second ran serially
after native profiling.


```powershell
$env:CARGO_BUILD_JOBS='6'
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

foreach ($case in 'mass','mixed','choke','interrupted','march') {
 & .\tools\formation_movement_profile.ps1 -Executable "$root/candidate-move.exe" -OutputDirectory "$root/results" -Divisions 100,500,1000,2000 -Repeats 1 -Strategic $case
 if (!$?) {exit 1}
}
foreach ($case in 'mass','mixed','choke','interrupted','march') {
 & .\tools\formation_movement_profile.ps1 -Executable "$root/candidate-move.exe" -OutputDirectory "$root/quiet" -Divisions 100,500,1000,2000 -Repeats 1 -Strategic $case
 if (!$?) {exit 1}
}
```

## Native input

A debug executable is required for these probes. `game.exe` is the copy
made after fixing terrain picking. `gate.exe` adds the compact fallback
width and the ordinary redeployment check. Use the final debug build for
both on a fresh run. The menu probe launches without scenario arguments.
The other probes use the ordinary Free Play CLI or the existing Italy
overview probe. Verify the PASS messages and screenshots, since Windows
PowerShell may print an empty process exit-code field.


```powershell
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
Invoke-PresentationTrials 'base-debug' 'baseline' @('wheelA','wheelB','guide-v12-loan','guide-march-direct','A-assigned','B-stacked')
Copy-Item "$build/debug/ech_app.exe" "$root/game.exe"
Invoke-PresentationTrials 'game' 'final' @('guide-redeploy-compare','guide-redeploy-redirect','guide-redeploy-interrupt','guide-redeploy-army','guide-redeploy-front','guide-redeploy-division','guide-redeploy-group','guide-redeploy-recover','wheelA','wheelB','guide-v12-loan','guide-march-direct','A-assigned','B-stacked','italy')
Invoke-PresentationTrials 'gate' 'ordinary' @('A-redeploy','B-redeploy')
```

The first Division run passed, then the first comparison run stalled on an
overhanging counter. The final native cases above include the correction.
The separate desktop attempt used this command in a fresh shell with the
environment above. The Windows automation client identified the game but
expired during window observation. This launch produced no verified OS input.


```powershell
$env:ECH_AUTHORITY_PASSIVE='1'
$env:ECH_AUTHORITY_GATE='redeploy'
$env:ECH_FORMATION_MARCH_CAPTURE="$root/desktop"
& "$root/gate.exe" --scenario=free-play --faction=A 2> "$root/desktop.log"
```

## Native frame measurements

Run these stages in separate clean shells with the environment above,
without other builds or games. The two candidate release builds bracket
the final pointer, compact layout and guide verification changes. The
second build is the one used for paired comparison. The initial mixed
attempt stopped at 5,000 before producing a timing capture. The complete
second series uses the same instrumentation.


```powershell
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/candidate-release.log"
if ($LASTEXITCODE -ne 0) {Get-Content "$root/candidate-release.log" -Tail 35;exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/candidate-app.exe"
Get-Content "$root/candidate-release.log" -Tail 3

function Invoke-ScaleTrial($exe,$label) {
foreach ($n in 1000,5000,10000,20000) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,base-debug,play -ErrorAction SilentlyContinue) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python -B tools/analyse_scalability.py "$root/$label" --counts $n | Set-Content "$root/$label-$n.jsonl" -Encoding ascii
    if ($LASTEXITCODE) {exit 1}
    "validated $label $n"
}
}
Invoke-ScaleTrial base-app before
Invoke-ScaleTrial candidate-app after
python -B tools/analyse_scalability.py "$root/before" "$root/after" | Set-Content "$root/paired.jsonl" -Encoding ascii
$env:ECH_SCALE_REDEPLOY='1'
Invoke-ScaleTrial candidate-app mixed
```

The full second series produced all twelve captures. Its first 1,000-unit
reference diverged on one wheel input. The original comparison rejected
it at frame 692. Preserve that observation separately and repeat the pair.


```powershell
$env:ECH_SCALE_REDEPLOY=$null
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/confirm-release.log"
if ($LASTEXITCODE -ne 0) {Get-Content "$root/confirm-release.log" -Tail 35;exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/confirm-app.exe"
Get-Content "$root/confirm-release.log" -Tail 3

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
foreach ($count in 1000,5000,10000,20000) {
    $env:ECH_SCALE_REDEPLOY=$null
    Invoke-ScaleTrial 'base-app' 'reference' $count
    Invoke-ScaleTrial 'confirm-app' 'after2' $count
    $env:ECH_SCALE_REDEPLOY='1'
    Invoke-ScaleTrial 'confirm-app' 'mixed2' $count
}
$env:ECH_SCALE_REDEPLOY=$null
python -B tools/analyse_scalability.py "$root/reference" "$root/after2" | Set-Content "$root/rematched.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
```

These are the replacement pair and comparisons, followed by the reverse
order run. Keep the three-argument function from the preceding block.


```powershell
Invoke-ScaleTrial base-app fresh 1000
Invoke-ScaleTrial confirm-app verified 1000
python -B tools/analyse_scalability.py "$root/fresh" "$root/verified" --counts 1000 | Set-Content "$root/one.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
python -B tools/analyse_scalability.py "$root/reference" "$root/after2" --counts 5000 10000 20000 | Set-Content "$root/three.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
python -B tools/analyse_scalability.py "$root/before" "$root/after2" | Set-Content "$root/final-match.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
foreach ($count in 20000,10000,5000,1000) {
    Invoke-ScaleTrial confirm-app finalrepeat $count
    Invoke-ScaleTrial base-app baserepeat $count
}
python -B tools/analyse_scalability.py "$root/fresh" "$root/verified" --counts 1000 --repeat "$root/baserepeat" "$root/finalrepeat" | Set-Content "$root/repeat-one.jsonl" -Encoding ascii
if ($LASTEXITCODE) {exit 1}
python -B tools/analyse_scalability.py "$root/reference" "$root/after2" --counts 5000 10000 20000 --repeat "$root/baserepeat" "$root/finalrepeat" | Set-Content "$root/repeat-three.jsonl" -Encoding ascii
exit $LASTEXITCODE
```

## Evidence

The CSVs use the script's phase definitions, percentiles and excluded
admission frames. Working set and private memory are in MiB. The screenshots
are unmodified RGB readbacks stored losslessly as PNG. The activity log
contains the checkpoint and gameplay lines from successful probes.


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
$dest='E:\Project-Echelon\docs\evidence\strategic-redeployment-v1'
foreach ($name in 'compare','division','army','front','redirect','interrupt','recover','group') {
    if (!(Select-String -LiteralPath "$root/final-guide-redeploy-$name.log" -Pattern 'guided redeployment smoke PASS' -Quiet)) {throw "Missing result $name"}
    Convert-RenderCapture "$root/final-guide-redeploy-$name/05-complete.ppm" "$dest/$name.png"
}
Convert-RenderCapture "$root/final-guide-redeploy-redirect/stage-4.ppm" "$dest/route.png"
Convert-RenderCapture "$root/final-guide-redeploy-compare/stage-2.ppm" "$dest/target.png"
Get-ChildItem $dest | Format-Table Name,Length
```

The frame exporter used the repository analyser on each raw prefix and
count. The following Python block gives the measurement extraction for
the CSVs when run from the repository root with the preceding output
directories. It also validates the paired workload. Keep any failed
attempts separate when repeating on another machine.

```python
from pathlib import Path
import json, csv,sys
src = Path("target/srv1")
dst = Path("docs/evidence/strategic-redeployment-v1")
sys.path.insert(0,'tools')
from analyse_scalability import load, compare,summarize, PHASES
def write(name, rows):
    with (dst / name).open('w',encoding='utf-8',newline='') as out:
        d = csv.DictWriter(out, fieldnames=list(rows[0]),lineterminator='\n')
        d.writeheader()
        d.writerows(rows)
stats=[]
metadata=[]
for n in [1000,5000,10000,20000]:
    items=[('before','initial-main'),('after','initial-implementation'),('fresh' if n==1000 else 'reference','main'),('verified' if n==1000 else 'after2','final'),('mixed2','mixed'),('baserepeat','main-repeat'),('finalrepeat','final-repeat')]
    if n==1000: items.extend([('reference','mismatched-main'),('after2','mismatched-final'),('mixed','initial-mixed')])
    for key,name in items:
        data=load(src/key,n)
        if name in ('main','initial-main','main-repeat'): ref=data
        if name in ('final','initial-implementation','final-repeat'): compare(ref,data)
        with (data.root/'memory.csv').open(encoding='utf-8-sig') as f:
            memory=next(csv.DictReader(f))
        meta=dict(roster=n,run=name,prefix=key,sha256=data.meta['executableSha256'],ticks=data.frames[-1]['tick_end'],backlog=max(int(f['backlog_ticks']) for f in data.frames),discarded_ns=sum(int(f['accumulator_discard_ns']) for f in data.frames),stacks=data.frames[835]['dense_stacks'],combats=data.frames[836]['battles'],ordered=data.frames[720]['moving'],transport=n*48//100 if 'mixed' in name else 0,movement_admission_ms=int(data.frames[719]['admission_ns'])/1e6,attack_and_stack_check_ms=int(data.frames[835]['admission_ns'])/1e6,peak_working_MiB=round(float(memory['peakWorkingBytes'])/2**20,2),sampled_private_MiB=round(float(memory['sampledPrivateBytes'])/2**20,2),digest1=data.digests[0],digest2=data.digests[1])
        metadata.append(meta)
        arrival=next(i for i in range(720,784) if not int(data.frames[i]['moving']))
        for phase,start,end in [*PHASES,('movement.active',720,arrival+1)]:
            s=summarize(data,start,end)
            row=dict(roster=n,run=name,phase=phase,samples=s['samples'],fps=s['fps'])
            for measure in ['frame_ms','main_ms','tick_ms']:
                for k in ['p50','p95','p99','max']:
                    row[measure+'_'+k]=s[measure].get(k,'')
            for k in ('ticks','backlog_max','discarded_ns','rss_MiB','private_MiB','moving_peak','battles_peak','faces_max','micro_visits','macro_visits','roots_added','active_movement_frames','active_battle_frames'):
                row[k]=s[k]
            stats.append(row)

write("native.csv",stats)
write("native-runs.csv",metadata)
```

The movement exporter reads the checked trials and whole-process memory
reports. It verifies equivalent outcomes between the first and serial runs.

```python
from pathlib import Path
import json, csv
src = Path('target/srv1')
dst = Path('docs/evidence/strategic-redeployment-v1')
dst.mkdir(exist_ok=True,parents=True)
def read(path):
    return json.loads(path.read_text(encoding='utf-8-sig'))
def write(name, rows):
    with (dst / name).open('w',encoding='utf-8',newline='') as out:
        d = csv.DictWriter(out, fieldnames=list(rows[0]),lineterminator='\n')
        d.writeheader()
        d.writerows(rows)
def add_ms(row, prefix, stats):
    for name, q in zip(['p50','p95','p99','max'],['median','p95','p99','maximum']):
        row[prefix+'_'+name+'_ms'] = round(stats[q]/1e6,6)
rows=[]
for case in ('mass','mixed','choke','interrupted','march'):
    d=src/'quiet'
    memory = read(d/(case+'-process-memory.json'))
    assert len(memory)==4
    for m in memory:
        x=read(d/f"{case}-{m['divisions']}-divisions.json")
        assert x['equal_final_authority_and_work'] and x['profile']=='release'
        assert x['outcome']==read(src/'results'/f"{case}-{m['divisions']}-divisions.json")['outcome']
        t=x['timings'][0]
        row=dict(workload=case,units=x['units'],cells=x['map_cells'],peak_working_MiB=round(m['peak_working_set_bytes']/1048576,2),active_ticks_s=round(t['active_ticks_per_second'],3),**x['outcome'])
        for name in ('active_tick','all_tick','admission'):
            add_ms(row,name,t[name+'_ns'])
        row['control_loss_ms']=round(t['control_loss_ns']/1e6,6) if t['control_loss_ns'] is not None else ''
        rows.append(row)

write('movement.csv',rows)
rows=[]
for key in ('100','500','1000','2000','choke'):
    x=read(src/f'base-{key}.json')
    m=x['cases'][0]
    o=m['outcome']
    assert m['exact_repeated_authority_and_work']
    w=o['planning_and_tick_work']
    row=dict(case=key,total=m['members'],active=m['marching_members'],delivered=x['ticks'],first_empty=o['first_empty_movement_tick'],arrived=o['arrived_members'],backlog=o['ending_movement_backlog'],admission_nodes=w['proposal_route_nodes'],searches=w['proposal_route_searches'])
    for name in ('admission','preview','tick'):
        add_ms(row,name,m['timing'][0][name+'_ns'])
    rows.append(row)
write('baseline-movement.csv',rows)
```

## Branch verification

Only the development branch is published. The file manifest is recorded
after staging, including the manifest itself.


```powershell
git diff --check e779fc1
git diff --cached --name-only e779fc1
git diff --cached --check e779fc1
git push --set-upstream origin Strategic-Redeployment-V1
git ls-remote origin refs/heads/main refs/heads/Strategic-Redeployment-V1
git rev-parse HEAD
git status --short --branch
```
