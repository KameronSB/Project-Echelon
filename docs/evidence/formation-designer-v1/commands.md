# Project Echelon · Formation Designer V1 verification record

[Acceptance](acceptance.md) · [All changed files](changed-files.md) · [Simulation measurements and commands](headless.md) · [Observations](observations.json) · [Rendered trials](native.json)

## Integration and review

The lead verified the main revision, read the design constraints, commissioned four parallel read-only reviews and agreed interfaces before implementation. Each specialist started in a separate detached worktree. Each launch specified `gpt-6.3-astra`, reasoning effort `high`, fresh context and no nested delegation. The launches were accepted with those settings and no fallback was used. The lead reviewed the changes and integrated them on `Formation-Designer-V1`. Scratch commit IDs below identify local work only.

| Specialist | Contribution | Independent checks |
|---|---|---|
| A · architecture, `bd4c9a9` | Immutable version history, slot tree, validation and rank, HQ and equipment accounting | Eight focused tests. Reviewed copy order, owner stability at tick zero, V20 and walkthroughs. A final review found that a historical attacker could be selected again from a shared battle. |
| B · support, `79a6839`, `54c6567` | Twelve company definitions, conservation and anti-tank projection, future reorganisation, combat cases | Five asset-backed combat tests at that stage. Reviewed target priorities, country authority, withdrawn units and stale preparations. |
| C · application, `6f71b39` | F2 editor, hierarchy and support controls, estimates, command and guide integration points | 938 application tests passed, 36 opt-ins skipped after updating the strategic strip button count. |
| D · verification, `e04ef99`, `8b58306`, `583457c` | Independent restart and allocation work, incremental command summaries and contact indexing | Reproduced the three old traces and measured the four physical workloads. The lead repeated all 16 populated cases with the integrated worker. |
| Lead | Commands, country checks, persistence, combat and pointer paths, guided and free play, integration, tests, desktop checks, profiling, captures and documentation | Added coverage for the review findings including repeated group order, actorless Halt, explicit priority and selection after withdrawal. |

## Environment and scope

Commands below ran under Windows PowerShell from `E:\Project-Echelon` unless a different working directory is indicated. Blocks represent separate sessions. The common environment applies to the lead's tests. The user-supplied V3 installation, archived executables and historical fixtures are local prerequisites. Use fresh output paths for a new run. The launcher IDs and temporary directories identify this measurement environment only. The existing game, user saves, map assets and a pre-existing whitespace edit in `presentation_probe.rs` were left alone. No new dependencies or map generation were needed.

```powershell
$root='E:\Project-Echelon\target\fd1'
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
```

The following blocks record the one-time branch setup and reference capture. The previous release executables matched the hashes recorded in Combat Support V2. The merge commit and previous development tip shared a source tree.

```powershell
if ((git rev-parse HEAD) -ne 'c162787b8ddfbf4d365c57938b9a7e7b6867587b') {throw "Baseline mismatch"}
git switch -c Formation-Designer-V1 c162787b8ddfbf4d365c57938b9a7e7b6867587b
if($LASTEXITCODE){exit 1}
foreach ($side in 'a','b','c','d') {
   git worktree add --detach "$root/$side" c162787b8ddfbf4d365c57938b9a7e7b6867587b
   if($LASTEXITCODE){exit 1}
}
git status --short --branch
```

```powershell
$ErrorActionPreference='Stop'
$ref=Get-Content docs/evidence/combat-support-v2/observations.json -Raw | ConvertFrom-Json
foreach ($item in 'app','move','replay') {
 $source="target/csv2/candidate-$item.exe"
 if ((Get-FileHash $source).Hash -ne $ref.executable_sha256."candidate-$item"){throw 'Mismatched executable'}
 Copy-Item -LiteralPath $source -Destination "$root/base-$item.exe"
}
New-Item -ItemType Directory -Force -Path "$root/isolated"|Out-Null
git rev-parse 'c162787^{tree}' '307c94b^{tree}'
"Baseline hashes matched"
```

### Specialist checks

A used a temporary interface while B worked independently. These early focused builds ran in the corresponding scratch checkouts. No temporary interface was included in the integration. D’s separate counting, timing and replay commands appear in [the measurement report](headless.md#reproduction).

```powershell
cargo +1.98.0 test -p ech_sim --lib --target-dir E:/Project-Echelon/target/csv2/abuild -j2 --offline --locked formation_templates -- --nocapture
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
cargo +1.98.0 test --offline --target-dir E:/Project-Echelon/target/csv2/bbuild -j2 -p ech_sim --test formation_designer_combat -- --include-ignored --nocapture
cargo +1.98.0 test -p ech_app --target-dir E:/Project-Echelon/target/afs1/dbuild -j3 --offline -- --quiet --test-threads 3
```

## Regression checks and integration

With the new assertions against old handlers, Halt failed with NoMovementPlan and a contextual gun order created a second combat. Both checks passed with the corrected handlers. The first guide build exposed a borrowed temporary step list. The corrected build retains the list for the full guide.

```powershell
cargo test -p ech_sim --lib designer_halt_active -- --nocapture *> "$root/red-halt.log"
Get-Content "$root/red-halt.log" -Tail 22
cargo test -p ech_app --bin ech_app designer_artillery_context -- --ignored --nocapture *> "$root/red-fire.log"
Get-Content "$root/red-fire.log" -Tail 24
```

```powershell
cargo check -p ech_app --all-targets *> "$root/client1.log"
Get-Content "$root/client1.log" -Tail 30
cargo test -p ech_sim --lib designer_halt_active -- --nocapture *> "$root/halt1.log"
Get-Content "$root/halt1.log" -Tail 20
cargo test -p ech_app --bin ech_app designer_artillery_context -- --ignored --nocapture *> "$root/fire1.log"
Get-Content "$root/fire1.log" -Tail 22
```

```powershell
rustfmt --edition 2024 --config skip_children=true crates/ech_app/src/guided/design.rs crates/ech_app/src/combat.rs
cargo build --locked -p ech_app *> "$root/draft2.log";$r=$LASTEXITCODE;Get-Content "$root/draft2.log" -Tail 38;if(!$r){Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/trainer.exe"};exit $r
```

An early combined test expected a direct attack to succeed beyond adjacency. The corrected fixture checks refusal at that range and successful deliberate attack on the adjacent unit. The final filter includes the overlapping marker and counter.

```powershell
cargo fmt -p ech_sim
$src=@((git diff c162787 --name-only -- crates/ech_app/src) + (git ls-files --others --exclude-standard -- crates/ech_app/src)) | Where-Object {$_ -like "*.rs" -and $_ -ne 'crates/ech_app/src/presentation_probe.rs'}
rustfmt --edition 2024 --config skip_children=true $src
if ($LASTEXITCODE) {exit 1}
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/lint1.log"
Get-Content "$root/lint1.log" -Tail 27
cargo test -p ech_app --bin ech_app -- designer_ designer::tests --include-ignored --nocapture *> "$root/ff1.log"
Get-Content "$root/ff1.log" -Tail 24
cargo test -p ech_sim --lib -- designer_ formation_templates support_companies --include-ignored --nocapture *> "$root/lib1.log"
Get-Content "$root/lib1.log" -Tail 21
```

```powershell
cargo fmt -p ech_sim
$src=@((git diff c162787 --name-only -- crates/ech_app/src) + (git ls-files --others --exclude-standard -- crates/ech_app/src)) | Where-Object {$_ -like "*.rs" -and $_ -ne 'crates/ech_app/src/presentation_probe.rs'}
rustfmt --edition 2024 --config skip_children=true $src
if ($LASTEXITCODE) {exit 1}
cargo build -p ech_app --locked --offline *> "$root/draft3.log"
if ($LASTEXITCODE) {Get-Content "$root/draft3.log" -Tail 26;exit 1}
Copy-Item "$build/debug/ech_app.exe" "$root/second.exe" -ErrorAction Stop
cargo test -p ech_app --bin ech_app -- designer_ designer::tests battle_marker_precedes --include-ignored --nocapture *> "$root/ff2.log"
Get-Content "$root/ff2.log" -Tail 18
```

## Builds and tests

The first full workspace test returned 101 because the old future-format assertion used version 20. Version 20 is now valid. The test now rejects version 21. The rerun passed. The application and simulation opt-in runs exclude private child entry points invoked by their parent tests. The release filter also excludes the historical fixture writer and separate measurements. No historical save was regenerated. The map tool printed usage.

```powershell
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example v3_playable_benchmark --target-dir $release *> "$root/release-workers.log"
if ($LASTEXITCODE) {Get-Content "$root/release-workers.log" -Tail 22;exit 1}
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/release-client.log"
if ($LASTEXITCODE) {Get-Content "$root/release-client.log" -Tail 28;exit 1}
Get-Content "$root/release-client.log" -Tail 5
```

```powershell
cargo check --workspace --all-targets *> "$root/check.log"
"check code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy.log"
"clippy code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo test --workspace --all-targets *> "$root/workspace.log"
"workspace code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo test -p ech_app macro -- --nocapture *> "$root/macro.log"
"macro code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo test -p ech_app overview -- --nocapture *> "$root/overview.log"
"overview code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo test -p ech_app --bin ech_app -- --include-ignored redeploy guided_ combat_support designer_ designer::tests battle_marker_precedes *> "$root/guided.log"
"guided code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker *> "$root/app-opt.log"
"app-opt code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo run -p ech_mapgen *> "$root/mapgen.log"
"mapgen code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo build --locked --offline -p ech_app *> "$root/debug.log"
"debug code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
cargo test -p ech_sim --test formation_designer_combat --test formation_designer_replay --test combat_support_replay -- --include-ignored --nocapture *> "$root/replay.log"
"replay code $LASTEXITCODE" | Tee-Object -FilePath "$root/suite.log" -Append
```

```powershell
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle *> "$root/v20-opt.log"
"v20-opt code $LASTEXITCODE" | Tee-Object -FilePath "$root/opts.log" -Append
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --test strategic_redeployment -- --include-ignored --test-threads=1 --skip _worker --nocapture *> "$root/v20-transport.log"
"v20-transport code $LASTEXITCODE" | Tee-Object -FilePath "$root/opts.log" -Append
cargo test --offline --locked --release -p ech_sim --target-dir target/pca/profile-build --lib redeployment_corridor_probe -- --ignored --nocapture --test-threads=1 *> "$root/v20-corridor.log"
"v20-corridor code $LASTEXITCODE" | Tee-Object -FilePath "$root/opts.log" -Append
```

```powershell
cargo check --workspace --all-targets *> "$root/check2.log"
"check code $LASTEXITCODE" | Tee-Object -FilePath "$root/rerun.log" -Append
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy2.log"
"clippy code $LASTEXITCODE" | Tee-Object -FilePath "$root/rerun.log" -Append
cargo test --workspace --all-targets *> "$root/workspace2.log"
"workspace code $LASTEXITCODE" | Tee-Object -FilePath "$root/rerun.log" -Append
```

The formatting checks ran in a clean checkout to include all committed code without reformatting the existing edit. Both passes found 41 included Rust sources.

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

The final independent review led to a separate marker selection test and a new release build. The checks below ran after filtering marker selections through the current engagement index.

```powershell
rustfmt --edition 2024 --config skip_children=true crates/ech_app/src/combat.rs
if ($LASTEXITCODE) {exit 1}
cargo test -p ech_app reopening_marker -- --nocapture *> "$root/marker-check.log"
Get-Content "$root/marker-check.log" -Tail 18
if ($LASTEXITCODE) {exit 1}
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/release-final.log"
Get-Content "$root/release-final.log" -Tail 5
if ($LASTEXITCODE) {exit 1}
cargo check --workspace --all-targets *> "$root/check3.log"
if ($LASTEXITCODE) {throw "check failed"}
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy3.log"
if ($LASTEXITCODE) {throw "clippy failed"}
cargo test --workspace --all-targets *> "$root/workspace3.log"
if ($LASTEXITCODE) {throw "workspace failed"}
cargo build -p ech_app *> "$root/debug-final.log"
if ($LASTEXITCODE) {exit 1}
```

```powershell
if (git -C "$root/verified" status --porcelain) { throw 'Verification checkout has changes' }
git -C "$root/verified" switch --detach (git rev-parse HEAD)
if ($LASTEXITCODE){exit 1}
Set-Location "$root/verified"
cargo fmt --all -- --check
if ($LASTEXITCODE) {exit 1}
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
if ($LASTEXITCODE) {exit 1}
Set-Location E:/Project-Echelon
```

The shell containing the last debug build returned 1 although the Cargo log ended in Finished. This explicit exit-code rerun produced zero for each step including the eight marker and designer tests.

```powershell
cargo test -p ech_app --bin ech_app -- reopening_marker designer_ designer::tests battle_marker_precedes --include-ignored --nocapture *> "$root/marker-suite.log"
"marker checks $LASTEXITCODE"
if ($LASTEXITCODE) {exit 1}
cargo build --release --locked --offline -p ech_app --target-dir $release *> "$root/release-current.log"
"release $LASTEXITCODE"
if ($LASTEXITCODE) {exit 1}
Copy-Item "$release/release/ech_app.exe" "$root/review-client.exe" -ErrorAction Stop
cargo check --workspace --all-targets *> "$root/check4.log"
"check $LASTEXITCODE"
if ($LASTEXITCODE) {exit 1}
cargo clippy --workspace --all-targets --all-features -- -D warnings *> "$root/clippy4.log"
"clippy $LASTEXITCODE"
if ($LASTEXITCODE) {exit 1}
cargo test --workspace --all-targets *> "$root/workspace4.log"
"workspace $LASTEXITCODE"
if ($LASTEXITCODE) {exit 1}
cargo build -p ech_app *> "$root/debug-current.log"
"debug $LASTEXITCODE"
exit $LASTEXITCODE
```

## Replay and simulation

The reference generation below used the checked archive. The comparison checked an existing checkpoint, the complete untimed outcome, all three V3 traces and each populated synthetic case. Stored hashes and comparisons are in [observations.json](observations.json).

```powershell
& "$root/base-replay.exe" --ticks=600 --repeats=2 "--output=$root/prior-replay"
if($LASTEXITCODE){exit 1}
& "$root/base-move.exe" --player --divisions=100 --repeats=1 "--write-checkpoint=$root/prior.echsave" "--output=$root/prior.json" *> "$root/prior-player.log"
if ($LASTEXITCODE) {exit 1}
```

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
python -B -c "import json;from pathlib import Path;p=Path('target/fd1');a,b=[json.loads((p/(s+'.json')).read_text(encoding='utf-8-sig')) for s in ['prior','legacy']];print(type(a),list(a.keys()) if type(a)==dict else len(a));print([k for k in a if a[k]!=b[k]][:12] if type(a)==dict else 'sequence')"
```

```powershell
foreach($case in 'loans','combat','mass','mixed'){
 foreach($count in 100,500,1000,2000){
    & "$root/candidate-move.exe" "--strategic=$case" --support --templates "--divisions=$count" --repeats=1 --ticks=280 "--output=$root/final-$case-$count.json" *> "$root/final-$case-$count.log"
    if ($LASTEXITCODE) {Get-Content "$root/final-$case-$count.log" -Tail 6;exit 1}
    "Validated $case $count"
 }
}
```

## Native sessions

Each call used the following runner. The probes route actual input through the application and assert the resulting state. The release guides also produced the walkthrough screenshots. The dedicated development builds cover both country controls, the wheel and the V2 overview. Output and saves are isolated per case.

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
```

```powershell
Invoke-PresentationTrials 'base-app' 'old' @('guide-support-reload','guide-fire-compare','guide-redeploy-division')
```

```powershell
$until=[DateTime]::UtcNow.AddMinutes(3)
while (!(Test-Path "$root/trainer.exe") -or ((Get-Item "$root/trainer.exe").Length -ne (Get-Item "$build/debug/ech_app.exe").Length)) {
  if([DateTime]::UtcNow -gt $until -or (Select-String -Path "$root/draft2.log" -Pattern '^error' -Quiet)){throw "Debug build unavailable"}
  Start-Sleep -Seconds 3
}
Invoke-PresentationTrials 'trainer' 'first' @('guide-design-marker','guide-design-fire','guide-design-halt','guide-design-regiment','guide-design-allocation','guide-design-guns','guide-design-compare','guide-design-division','guide-design-brigade','guide-design-reload')
```

```powershell
$until=[DateTime]::UtcNow.AddMinutes(3)
while (!(Test-Path "$root/second.exe") -or ((Get-Item "$root/second.exe").Length -ne (Get-Item "$build/debug/ech_app.exe").Length)) {
  if([DateTime]::UtcNow -gt $until -or (Select-String -Path "$root/draft3.log" -Pattern '^error' -Quiet)){throw "Debug build unavailable"}
  Start-Sleep -Seconds 3
}
Invoke-PresentationTrials 'second' 'second' @('guide-design-marker','guide-design-allocation','guide-design-guns','guide-design-compare','guide-design-reload')
```

```powershell
Copy-Item "$release/release/ech_app.exe" "$root/candidate-app.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/native-prefs"
Invoke-PresentationTrials 'candidate-app' 'native' @('guide-design-regiment','guide-design-division','guide-design-guns','guide-design-compare','guide-design-allocation','guide-design-brigade','guide-design-reload','guide-design-fire','guide-design-halt','guide-design-marker','guide-support-at','guide-support-armour','guide-support-aa','guide-support-division','guide-support-defence','guide-support-crossing','guide-support-loan','guide-support-reload','guide-support-transport','guide-fire-reserve','guide-fire-organisation','guide-fire-compare','guide-fire-classes','guide-fire-range','guide-fire-regiment','guide-fire-ammo','guide-fire-heavy','guide-fire-ai','guide-fire-reload','guide-roles-division','guide-roles-loan','guide-roles-transfer','guide-roles-transport','guide-roles-mobility','guide-roles-terrain','guide-roles-recon','guide-roles-armour','guide-redeploy-compare','guide-redeploy-division','guide-redeploy-army','guide-redeploy-front','guide-redeploy-redirect','guide-redeploy-recover','guide-redeploy-interrupt','guide-redeploy-group','guide-v12-loan','guide-march-direct','guide-v12-defended')

Copy-Item "$build/debug/ech_app.exe" "$root/debug-client.exe" -ErrorAction Stop
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/gates-prefs"
Invoke-PresentationTrials 'debug-client' 'gates' @('A-assigned','B-assigned','A-unassigned','B-unassigned','A-stacked','B-stacked','A-selection','B-selection','A-redeploy','B-redeploy','wheelA','wheelB','italy')
```

```powershell
$env:ECH_SAVE_DIRECTORY="$root/isolated/cargo-run-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/cargo-run-prefs"
$env:ECH_GUIDED_CAPTURE="$root/cargo-run"
$env:ECH_GUIDED_LESSON="design-regiment"
$env:ECH_HELP_AUDIT='1'
cargo run -p ech_app *> "$root/cargo-run.log"
$r=$LASTEXITCODE
Get-Content "$root/cargo-run.log" -Tail 7
exit $r
```

### Windows desktop

The OS-level checks used separate copies with the normal Free Play controls. The second launch reached Free Play. The user stopped Computer Use before a click on the old build could be observed. See [the pointer record](acceptance.md#desktop-input) for the observed controls and results.

```powershell
$env:ECH_FRONTAGE_REVIEW='design-fire'
$env:ECH_SAVE_DIRECTORY="$root/isolated/desktop-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/desktop-prefs"
Copy-Item -LiteralPath "$root/second.exe" -Destination "$root/designer-desktop.exe" -ErrorAction Stop
$p=Start-Process -FilePath "$root/designer-desktop.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -RedirectStandardError "$root/desktop.log" -RedirectStandardOutput "$root/desktop.out" -PassThru
$p.Id
Start-Sleep -Seconds 5
Get-Content "$root/desktop.log" -Tail 2
```

```powershell
$env:ECH_FRONTAGE_REVIEW='fire-compare'
$env:ECH_SAVE_DIRECTORY="$root/isolated/previous-saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root/isolated/previous-prefs"
Copy-Item -LiteralPath "$root/base-app.exe" -Destination "$root/previous-desktop.exe" -ErrorAction Stop
$p=Start-Process -FilePath "$root/previous-desktop.exe" -ArgumentList '--scenario=free-play','--faction=A' -WindowStyle Hidden -RedirectStandardError "$root/previous-desktop.log" -RedirectStandardOutput "$root/previous-desktop.out" -PassThru
$p.Id
Start-Sleep -Seconds 5
Get-Content "$root/previous-desktop.log" -Tail 2
```

### Rendered profiles

These are the two paired series. The first control run was repeated after detecting overlapping build activity. During the repeat series the separate archived desktop copy remained open. The second series reversed the order and interleaved old and new builds at each size. Workload, camera, admission and per-phase checks appear below. The profile script records the executable and map digests for every case.

```powershell
function Invoke-ScaleTrial($exe,$label,$counts) {
foreach ($n in $counts) {
    $until = [DateTime]::UtcNow.AddMinutes(10)
    while ((Get-Process cargo,rustc,candidate-app,debug-client,candidate-move,formation_movement_benchmark,base-move,counter -ErrorAction SilentlyContinue | Where-Object Id -notin 28820,30536) -and [DateTime]::UtcNow -lt $until) {Start-Sleep -Seconds 3}
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/$exe.exe" -OutputDirectory "$root/$label-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -AllowOtherGame -IdleLauncherIds @(28820,30536)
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
Copy-Item "$release/release/ech_app.exe" "$root/scale-client.exe" -ErrorAction Stop
Invoke-ScaleTrial scale-client support @(20000,1000,5000,10000)
python -B tools/analyse_scalability.py "$root/oldsupport" "$root/support" | Set-Content "$root/compared.jsonl" -Encoding ascii
"scale result $LASTEXITCODE"
```

```powershell
$until=[DateTime]::UtcNow.AddMinutes(12)
while (!(Test-Path "$root/gates-italy.log") -or !(Select-String -Path "$root/gates-italy.log" -Pattern 'overview capture: PASS' -Quiet) -or (Get-Process debug-client -ErrorAction SilentlyContinue)) {
   if([DateTime]::UtcNow -gt $until){throw "Review probes not finished"}
   Start-Sleep -Seconds 5
}
foreach($count in 1000,5000,10000,20000) {
   Invoke-ScaleTrial scale-client repeat @($count)
   Invoke-ScaleTrial base-app oldrepeat @($count)
}
python -B tools/analyse_scalability.py "$root/oldrepeat" "$root/repeat" | Set-Content "$root/compared2.jsonl" -Encoding ascii
if ($LASTEXITCODE) {throw "repeat comparison failed"}
```

## Captures and results

Full-frame lossless conversion of selected RGB buffers to PNG used the Windows encoder. The evidence collector validates raw captures before writing the two summaries.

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
Convert-RenderCapture "$root/native-guide-design-regiment/01-choice.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/choice.png"
Convert-RenderCapture "$root/native-guide-design-regiment/stage-5.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/regiment.png"
Convert-RenderCapture "$root/native-guide-design-division/stage-6.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/division.png"
Convert-RenderCapture "$root/native-guide-design-guns/05-complete.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/guns.png"
Convert-RenderCapture "$root/native-guide-design-compare/05-complete.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/compare.png"
Convert-RenderCapture "$root/native-guide-design-allocation/stage-8.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/allocation.png"
Convert-RenderCapture "$root/native-guide-design-brigade/stage-5.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/brigade.png"
Convert-RenderCapture "$root/native-guide-design-reload/stage-9.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/reload.png"
Convert-RenderCapture "$root/native-guide-design-fire/stage-2.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/fire.png"
Convert-RenderCapture "$root/native-guide-design-fire/stage-3.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/assigned.png"
Convert-RenderCapture "$root/native-guide-design-fire/05-complete.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/pulse.png"
Convert-RenderCapture "$root/native-guide-design-halt/stage-1.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/halt.png"
Convert-RenderCapture "$root/native-guide-design-halt/05-complete.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/withdrawn.png"
Convert-RenderCapture "$root/native-guide-design-marker/stage-0.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/target.png"
Convert-RenderCapture "$root/native-guide-design-marker/05-complete.ppm" "E:/Project-Echelon/docs/evidence/formation-designer-v1/marker.png"
```

```powershell
@'
from pathlib import Path
import json, re, hashlib, csv

r = Path("target/fd1")
ev = Path("docs/evidence/formation-designer-v1")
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


def check_workers():
    measured = load(ev / "headless.json")["candidate"]
    rerun = {}
    for name, record in measured.items():
        case, n = name.split("-")
        current = load(r / f"final-{case}-{int(n)//10}.json")
        expected = {k:v for k,v in record.items() if k not in ("timings", "memory", "allocation")}
        current.pop("timings")
        assert current == expected, name
        assert current["template_revisions"] == 64
        rerun[name] = {k:current[k] for k in ["deployment_digest","final_digest","template_revisions","outcome"]}
    assert len(rerun) == 16
    return rerun

def check_logs():
    totals = {}
    for key in ("workspace2", "workspace3", "marker-check", "workspace4", "marker-suite", "macro", "overview", "guided", "app-opt", "lib1", "ff2",
                "replay", "v20-opt", "v20-transport", "v20-corridor"):
        detail = log(key)
        results = re.findall(r"^test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;", detail, re.M)
        assert results and "test result: FAILED" not in detail, key
        totals[key] = dict(zip(("passed", "failed", "ignored"),
                               [sum(map(int, group)) for group in zip(*results)]))
        totals[key]["result_lines"] = len(results)
    for key in ("release-client", "release-final", "release-current", "check4", "clippy4", "debug-current", "check3", "clippy3", "debug-final", "release-workers", "check2", "clippy2", "debug", "mapgen"):
        assert "Finished " in log(key) and "\nwarning:" not in log(key), key
    runs = {}
    for name in GUIDES + GATES:
        detail = log(name)
        if "guide-" in name:
            assert "smoke PASS" in detail, name
            if "-support-" in name or "-design-" in name:
                assert "observed all" in detail, name
        else:
            assert any(term in detail for term in ("gate PASS", "authority and selection preserved",
                                                  "overview capture: PASS")), name
        runs[name] = [line for line in detail.splitlines() if re.search(
            "guide step|recipients=|initial fronts=|occupants=|Echelon observed|smoke PASS|Echelon (saved|loaded): name=|gate assigned=| admission |"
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
    binaries = ("base-app", "base-move", "base-replay", "trainer", "candidate-app",
                "candidate-move", "candidate-replay", "debug-client", "second","designer-desktop","scale-client","review-client")
    hashes = {name: sha(r / (name + ".exe")) for name in binaries}
    save("observations", dict(executable_sha256=hashes, test_results_including_children=totals,
                              legacy_trace_sha256=traces, restart=live["restart"],
                              outcome=live["outcome"], client_runs=runs, integrated_runs=check_workers()))
    print(len(runs), "observed sessions", totals)


def read_scale(label, n):
    folder = r / f"{label}-{n}"
    lines = [json.loads(line) for line in folder.with_suffix(".jsonl").read_text().splitlines()]
    m = lines[0]
    file, = (folder / "manual").glob("ech-timing*.txt")
    flags = [line for line in file.read_text(encoding="utf8").splitlines() if line.startswith(
        ("ECH_SCALE_", "artillery_", "operational_guns", "specialists=", "anti_tank_duties=",
         "engineer_duties=", "air_duties="))]
    work = re.findall(r"(movement_searches|movement_nodes_visited|command_summary_units|command_summary_children): (\d+)",
                      file.read_text(encoding="utf8"))
    assert len(work) == 8 and all(int(v) == 0 for _, v in work[:4])
    m["work"] = {k: int(v) for k, v in work[4:]}
    assert flags.count('ECH_SCALE_REDEPLOY=Some("1")') == 2
    if label.endswith("mix"):
        assert flags.count("ECH_SCALE_ROLES=1") == 2
    else:
        assert flags.count("ECH_SCALE_ARTILLERY=1") == 2
        assert flags.count(f"artillery_battalions={n // 10}") == 2
        assert int([s for s in flags if s.startswith("artillery_pulses=")][-1].split("=")[1]) > 0
    if label.endswith(("support", "repeat")):
        assert flags.count("ECH_SCALE_SUPPORT=1") == flags.count("air_duties=0") == 2
        for field in ("anti_tank_duties", "engineer_duties"):
            assert int([s for s in flags if s.startswith(field + "=")][-1].split("=")[1]) > 0
    md = load(folder / "run.json")
    exe = "base-app" if label.startswith("old") else "scale-client"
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
              for label in ("oldsupport", "support", "oldrepeat", "repeat")}
    for label in ("support","repeat"):
        for n in counts:
            a, b = matrix["old" + label][n], matrix[label][n]
            for field in ("authority", "role_flags", "map_sha256", "ticks", "four_unit_stacks"):
                assert a[field] == b[field], (label, n, field)
            for metric in ("movement_searches", "movement_nodes_visited", "command_summary_children"):
                assert a["work"][metric] == b["work"][metric]
            assert b["work"]["command_summary_units"] < a["work"]["command_summary_units"]
            for phase, first in a["phases"].items():
                second = b["phases"][phase]
                for metric in ("views", "micro_visits", "macro_visits", "roots_added",
                               "ticks", "battles_peak", "faces_max"):
                    assert first[metric] == second[metric], (label, n, phase, metric)
    for label in ("oldsupport","support","oldrepeat","repeat"):
        for n in counts:
            assert matrix[label][n]["authority"] == matrix["oldsupport"][n]["authority"]
            # Image traffic reflects the presentation cache. Report differences
            # separately instead of using upload counts as simulation inputs.
            p = matrix[label][n]["phases"]
            print(label,n,"wheel writes",p["wheel"]["image_writes"],"movement writes",p["movement"]["image_writes"])
    save("native", matrix)
    print("Verified", len(matrix) * len(counts), "render trials")


GUIDES = [
    "native-guide-design-regiment",
    "native-guide-design-division",
    "native-guide-design-guns",
    "native-guide-design-compare",
    "native-guide-design-allocation",
    "native-guide-design-brigade",
    "native-guide-design-reload",
    "native-guide-design-fire",
    "native-guide-design-halt",
    "native-guide-design-marker",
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
    "old-guide-fire-compare",
    "old-guide-support-reload",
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
'@ | python -B -
```
