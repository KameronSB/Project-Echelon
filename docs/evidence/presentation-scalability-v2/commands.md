# Project Echelon · Presentation Scalability V2 commands

These are the PowerShell build, test, capture, analysis and publication
commands. Run at the repository root. Output directories are per trial.
The native script refuses to time runs alongside a compiler or another
game. The checks used the installed 1.98.0 toolchain, the existing map
packages and separate save and HUD directories. No network dependency
updates or map generation ran.

## Source and builds

```powershell
git status --short --branch
git rev-parse HEAD main origin/main
git ls-remote --heads origin main Presentation-Scalability-V2
git switch -c Presentation-Scalability-V2
$root = 'E:\Project-Echelon\target\psv2'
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
foreach ($member in @('a','b','c','d','reference')) {
    git worktree add --detach "target/psv2/$member" d2b517303670403f2c1351466a95cf4740a91a92
}
```

The committed archive contains the exact three-file reference overlay
for the detached main checkout. To reconstruct the reference build, extract
`profiles.zip` and copy its `reference` contents over the clean detached
checkout. For example, after extracting to `$root/recheck` run the following.

```powershell
Copy-Item "$root/recheck/reference/*" -Destination "$root/reference" -Recurse -Force
Push-Location "$root/reference"
cargo build --release --locked --offline -p ech_app --target-dir "$release"
Copy-Item -LiteralPath "$release/release/ech_app.exe" -Destination "$root/reference-v2.exe"
Pop-Location
cargo build --release --locked --offline -p ech_app --target-dir "$release"
Copy-Item -LiteralPath "$release/release/ech_app.exe" -Destination "$root/opt3.exe"
cargo build --locked --offline -p ech_app
Copy-Item -LiteralPath "$build/debug/ech_app.exe" -Destination "$root/play4.exe"
```

The baseline wheel reproduction used the debug application at d2b5173
with the wheel observer and registration added, logging failure in place
of the new pass assertions. The earlier development executables were
copies produced by the same build commands. They are identified in the
trace notes below. The `old`, `play`, `play2` and `play3` names refer to
intermediate debug builds. The final debug and release names are `play4`
and `opt3` respectively. Cargo's release build emits existing unused debug-probe
warnings. The required strict Clippy command is a development-profile check.

## Verification

```powershell
cargo fmt --all
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
"files $($files.Count)"
rustfmt --edition 2024 --check $files
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo test -p ech_app --all-targets -- --ignored --test-threads=1 --skip _worker
cargo run -p ech_mapgen
cargo test -p ech_sim --lib player_order_ -- --include-ignored --nocapture
cargo test -p ech_sim --test tactical_advance_authority -- --ignored --nocapture --test-threads=1 --skip _worker
cargo test -p ech_app --bin ech_app guided -- --include-ignored
cargo test --offline --locked --release --workspace --exclude ech_app --all-targets --target-dir target/pca/profile-build -- --ignored --test-threads=3 --skip _worker --skip capture_historical_free_play_checkpoints --skip measurement --skip measure_save_load_idle
cargo test -p ech_app windows_coalesced -- --nocapture
python -B -m unittest discover -s tools -p test_analyse_scalability.py -v
git diff --check d2b517303670403f2c1351466a95cf4740a91a92
```

The include scan found 41 files. `ech_mapgen` printed usage. The opt-in
tests used existing historical fixtures. Worker tests run under their
parents. Historical checkpoint creation and the unrelated measurement
filters in the release command were excluded.

## Native tests

These commands use the debug executable directly. Each case starts a fresh
process. The Italy case is the `ECH_OVERVIEW_CAPTURE=1` run with
`--scenario=italy`. The guide, wheel and authority probes check game state,
receipts, rendered controls or hit geometry. The log assertions are required
even if the process exits normally.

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
Invoke-PresentationTrials 'play' 't2' @('guide-v12-loan','wheelA','wheelB','A-selection','B-stacked','A-assigned','B-assigned','B-unassigned','guide-march-direct','guide-v12-defended')
Invoke-PresentationTrials 'play4' 't4' @('guide-v12-loan','wheelA','wheelB','italy','A-selection','B-stacked','guide-march-direct')
```

The t2 and t4 runs bracket the raw-input, pooled widget and tooltip
refinements. For a fresh replay use `play4` for both. Run the optional
manual witness in a fresh shell with the common environment, without the
scripted probe switches.

```powershell
$env:ECH_ZOOM_WATCH="$root/windows"
& "$root/play2.exe" --scenario=free-play --faction=A *> "$root/os.log"
```

The exploratory Windows run used `play2.exe`. The first wheel input was
ten lines over a Division, followed by a click on U1004 and a fast drag.
The sampled endpoints coincided. The next witness used `play3.exe` with
`ECH_ZOOM_WATCH=$root/windows3`. Desktop automation was stopped with Escape
before the retest. To repeat with a fresh build use `play4.exe`. Keep
the game paused. Scroll in, click a single unit, draw a rectangle around
at least two units and scroll out to Regional. The passive witness exits
after those observations and a state-equality check.

## Quiet profiles

These commands ran separately from the native tests. Scored order was
reference, candidate, reference, candidate. The second pair reverses
roster order. Diagnostics and screenshots are separate processes. The
initial reference and its diagnostic run preceded integration. The new
screenshot option is disabled for every scored run.

```powershell
$ErrorActionPreference='Stop'
foreach ($n in 1000,5000,10000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/reference-v2.exe" -OutputDirectory "$root/before1-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/before1" --counts $n > "$root/before1-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated before1 $n"
}
foreach ($n in 20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/reference-v2.exe" -OutputDirectory "$root/gpu-before-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -RenderDiagnostics
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/gpu-before" --counts $n > "$root/gpu-before-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated gpu-before $n"
}
foreach ($n in 1000,5000,10000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt3.exe" -OutputDirectory "$root/after1-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/after1" --counts $n > "$root/after1-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated after1 $n"
}
foreach ($n in 20000,10000,5000,1000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/reference-v2.exe" -OutputDirectory "$root/before2-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/before2" --counts $n > "$root/before2-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated before2 $n"
}
foreach ($n in 20000,10000,5000,1000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt3.exe" -OutputDirectory "$root/after2-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/after2" --counts $n > "$root/after2-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated after2 $n"
}
foreach ($n in 20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt3.exe" -OutputDirectory "$root/gpu-after-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -RenderDiagnostics
    if (!$?) {exit 1}
    python tools/analyse_scalability.py "$root/gpu-after" --counts $n > "$root/gpu-after-$n.jsonl"
    if ($LASTEXITCODE) {exit 1}
    "validated gpu-after $n"
}
foreach ($n in 20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable "$root/opt3.exe" -OutputDirectory "$root/proof3-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -Scalability -ScaleScreenshots
    if (!$?) {exit 1}

    if ($LASTEXITCODE) {exit 1}
    "validated proof3 $n"
}
python tools/analyse_scalability.py "$root/before1" "$root/after1" --repeat "$root/before2" "$root/after2" | Set-Content -Encoding ascii "$root/paired.jsonl"
if ($LASTEXITCODE) {exit 1}
python tools/analyse_scalability.py "$root/gpu-before" "$root/gpu-after" --counts 20000 | Set-Content -Encoding ascii "$root/gpu-paired.jsonl"
if ($LASTEXITCODE) {exit 1}
```

To recompute from the checked-in archive, extract into a fresh directory.
Pass the extracted directory prefixes in place of the originals.

```powershell
Expand-Archive -LiteralPath docs/evidence/presentation-scalability-v2/profiles.zip -DestinationPath "$root/recheck"
python tools/analyse_scalability.py "$root/recheck/before1" "$root/recheck/after1" --repeat "$root/recheck/before2" "$root/recheck/after2"
python tools/analyse_scalability.py "$root/recheck/gpu-before" "$root/recheck/gpu-after" --counts 20000
```

The profile archive contains all inputs needed to reproduce the JSONL.
The CSV files flatten each run's FPS, frame/schedule distributions and work
counters. The captures use lossless RGB PNG encoding of the renderer PPM
outputs. Filenames and their original probe frames follow.

| PNG | Capture |
|---|---|
| [choice](choice.png) | `t4-guide-v12-loan/01-choice.ppm` |
| [tactical](tactical.png) | `t4-guide-v12-loan/17-Tactical.ppm` |
| [regiment](regiment.png) | `t4-guide-v12-loan/10-Regiment.ppm` |
| [division](division.png) | `t4-guide-v12-loan/11-Division.ppm` |
| [corps](corps.png) | `t4-guide-v12-loan/12-Corps.ppm` |
| [regional](regional.png) | `t4-guide-v12-loan/13-Regional.ppm` |
| [stack](stack.png) | `t4-guide-v12-loan/22-stack.ppm` |
| [hq](hq.png) | `t4-guide-v12-loan/24-unit.ppm` |
| [parent](parent.png) | `t4-guide-v12-loan/25-parent.ppm` |
| [help](help.png) | `t4-wheelA/288-overview-help.ppm` |
| [windows-click](windows-click.png) | `windows/02-click.ppm` |
| [side-b](side-b.png) | `t4-wheelB/151-Auto - Division.ppm` |
| [crowded](crowded.png) | `proof3-20000/manual/proof-494-crowded-pan.ppm` |
| [dense](dense.png) | `proof3-20000/manual/proof-810-dense.ppm` |
| [operational](operational.png) | `proof3-20000/manual/proof-168-operational.ppm` |
| [side-b-combat](side-b-combat.png) | `t4-B-stacked/04-combat.ppm` |

## Branch publication

```powershell
git add -- crates/ech_app/src/timing_capture.rs crates/ech_app/src/timing_capture/scale.rs tools/analyse_scalability.py tools/command_ux_render_profile.ps1
if ($LASTEXITCODE) {exit 1}
git diff --cached --check
if ($LASTEXITCODE) {exit 1}
git commit -m "Instrument matched release workloads and validate scalability traces"
if ($LASTEXITCODE) {exit 1}

git add -- crates/ech_app/src/camera.rs crates/ech_app/src/counter_access.rs crates/ech_app/src/counter_hover.rs crates/ech_app/src/counter_style.rs crates/ech_app/src/counter_style/batch.rs crates/ech_app/src/force_presentation_probe.rs crates/ech_app/src/formation_overview_ui.rs crates/ech_app/src/macro_overview_ui.rs crates/ech_app/src/macro_units.rs crates/ech_app/src/operational_ui/local_inspector.rs crates/ech_app/src/operational_ui/unit_inspector.rs crates/ech_app/src/overview.rs crates/ech_app/src/selection.rs crates/ech_app/src/session.rs crates/ech_app/src/toolbar.rs crates/ech_app/src/ui_theme.rs crates/ech_app/src/units.rs crates/ech_app/src/units/micro_stacks.rs crates/ech_app/src/command_input_probe.rs crates/ech_app/src/frontline_objective_probe.rs
if ($LASTEXITCODE) {exit 1}
git diff --cached --check
if ($LASTEXITCODE) {exit 1}
git commit -m "Project effective commands by zoom and batch selectable local stacks"
if ($LASTEXITCODE) {exit 1}

git add -- crates/ech_app/src/combat.rs crates/ech_app/src/command_cards.rs crates/ech_app/src/command_tray.rs crates/ech_app/src/context_help.rs crates/ech_app/src/defensive.rs crates/ech_app/src/frontline_objective.rs crates/ech_app/src/guided.rs crates/ech_app/src/hud.rs crates/ech_app/src/hud/strategic/tooltip.rs crates/ech_app/src/main.rs crates/ech_app/src/oob_panel.rs crates/ech_app/src/operational_ui.rs crates/ech_app/src/operational_ui/dossier.rs crates/ech_app/src/personnel_ui.rs crates/ech_app/src/personnel_ui/tooltips.rs crates/ech_app/src/presentation_probe.rs crates/ech_app/src/presentation_regression.rs crates/ech_app/src/save_load.rs crates/ech_app/src/scenario_catalogue/reviews.rs
if ($LASTEXITCODE) {exit 1}
git diff --cached --check
if ($LASTEXITCODE) {exit 1}
git commit -m "Guide stack promotion and provide contextual button and shortcut help"
if ($LASTEXITCODE) {exit 1}

git add -- tools/analyse_scalability.py tools/test_analyse_scalability.py
if ($LASTEXITCODE) {exit 1}
git diff --cached --check
if ($LASTEXITCODE) {exit 1}
git commit -m "Verify camera precision and forced face parity across release trials"
if ($LASTEXITCODE) {exit 1}

git add -- README.md docs/architecture.md docs/presentation-scalability-v2.md docs/presentation-scalability-v2-verification.md docs/evidence/presentation-scalability-v2
if ($LASTEXITCODE) {exit 1}
$files='docs/evidence/presentation-scalability-v2/files.txt'
@((git diff --cached --name-only d2b517303670403f2c1351466a95cf4740a91a92)) + @($files) | Sort-Object -Unique | Set-Content -Encoding ascii -LiteralPath $files
git add -- $files
git diff --cached --check d2b517303670403f2c1351466a95cf4740a91a92
git commit -m "Document zoom and stack controls with reproducible release profiles"
git diff --check d2b517303670403f2c1351466a95cf4740a91a92
git status --short --branch
git push -u origin Presentation-Scalability-V2
git ls-remote --heads origin main Presentation-Scalability-V2
git rev-parse HEAD main origin/Presentation-Scalability-V2
```
