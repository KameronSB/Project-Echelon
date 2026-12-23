# Project Echelon · Player Command Authority V1 verification commands

Run from the repository root on Windows with the existing V3 package.
Names such as `play.exe` below refer to copies of the corresponding
debug executable. Each trial requires a new output directory. The only
changes to the baseline game for the reproduction were the new debug probe
and its registration. Neither test setup replaced a player save.

## Refs and builds

```powershell
git status --short --branch
git rev-parse HEAD origin/main
git ls-remote --heads origin main Player-Command-Authority-V1
git switch -c Player-Command-Authority-V1
foreach ($member in @('a','b','c','d')) {git worktree add --detach "target/pca/$member" 83b7a72}
cargo --version
rustc --version
$root='E:\Project-Echelon\target\pca'
$build="$env:TEMP\Project-Echelon-build\4d9d9284590d"
$env:CARGO_NET_OFFLINE='true'
$env:ECH_V3_ASSET_DIR="E:\Project-Echelon\map-generation\output\northern-italy-v3"
$env:ECH_SAVE_DIRECTORY="$root\isolated\saves"
$env:ECH_HUD_PREFS_DIRECTORY="$root\isolated\prefs"
$env:ECH_TEST_ARTIFACT_DIRECTORY="$root\isolated"
$env:ECH_V31_LEGACY_CHECKPOINTS="E:\Project-Echelon\target\tfa11\legacy"
$env:ECH_V1_OPPONENT_SAMPLE="$env:TEMP\ech-cux1-79647c9\pre-v1-saves\Opponent B 15024.echsave"
$env:ECH_TACTICAL_LEGACY="E:\Project-Echelon\target\tfa11\active-legacy"
$env:ECH_TACTICAL_V11_LEGACY="E:\Project-Echelon\target\tfa11\policy2"
$env:ECH_TACTICAL_V12_LEGACY="E:\Project-Echelon\target\tfa12\policy3"
$env:CARGO_BUILD_JOBS=6
cargo build --offline --locked -p ech_app
cargo test -p ech_app --no-run
cargo test -p ech_app --bin ech_app
cargo test -p ech_sim --lib player_order_division -- --include-ignored --nocapture
cargo test -p ech_sim --lib player_order_ -- --include-ignored --nocapture
cargo build --release --locked --offline -p ech_app --target-dir target/pca/profile-build
```

The default stable installation reported a missing cargo-fmt component.
The installed 1.98.0 stable toolchain provided both rustfmt and Clippy.
The first app-only run exposed one Ctrl timing regression. The half-second
boundary is now tested explicitly.

## Integrated verification

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
$env:ECH_TACTICAL_V11_DRAWING_OUTPUT="$root/drawing-integrated.csv"
cargo fmt --all
cargo fmt --all -- --check
$files = Get-ChildItem crates -Filter *.rs -Recurse | Select-String -Pattern 'include!\("([^"]+\.rs)"\)' | ForEach-Object { Join-Path (Split-Path $_.Path) $_.Matches[0].Groups[1].Value } | Sort-Object -Unique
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
git diff --check 83b7a72
```

The release pass excludes worker entry points invoked by parent tests,
the historical checkpoint writer and separate instrumentation measurements.
See the [report](../../player-command-authority-v1-verification.md) for outcomes.

## Free Play pointer runs

The first script expects a fresh PowerShell without inherited ECH settings.
The passive tests use Windows input after the harness centres the camera.
In the assigned trial the setup uses the live command tray and frontline
tool before control passes to the operator. A baseline failure is expected
when the old game creates a plan or refuses the click.

```powershell
$root='E:\Project-Echelon\target\pca'
$env:BEVY_ASSET_ROOT='E:\Project-Echelon'
& .\tools\player_authority_native.ps1 -Binary "$root/baseline.exe" -OutputDirectory "$root/old01" -Side A
& .\tools\player_authority_native.ps1 -Binary "$root/candidate.exe" -OutputDirectory "$root/gate01"
& .\tools\player_authority_native.ps1 -Binary "$root/candidate.exe" -OutputDirectory "$root/os01" -Side A -Mode unassigned -Passive
& .\tools\player_authority_native.ps1 -Binary "$root/play.exe" -OutputDirectory "$root/gate02" -Side B -Mode assigned,stacked
& .\tools\player_authority_native.ps1 -Binary "$root/play.exe" -OutputDirectory "$root/sel01" -Side A -Mode selection
& .\tools\player_authority_native.ps1 -Binary "$root/full.exe" -OutputDirectory "$root/os02" -Side A -Mode assigned -Passive
```

The initial B assigned trial used two Divisions whose HQs shared a stack
with the new Corps. The follow-up tests both an exposed command post
and selection through that stack. The last passive run was interrupted.

## Guided runs

Use the isolated settings from the first block. The browser harness uses
rendered controls and Bevy pointer input. The last two trial directories
in the pointer commands above are independent of this browser run.

```powershell
foreach ($lesson in 'v12-defended','march-direct') {
    $env:ECH_GUIDED_CAPTURE="$root/guide01-$lesson"
    $env:ECH_GUIDED_LESSON=$lesson
    & "$root/full.exe" *> "$root/guide01-$lesson.log"
}
```

The integrated probe also accepts `v12-piacenza`. Its assigned objective
can be checked with the same command and a fresh output directory.

## Profile protocol

Use a fresh detached worktree at `83b7a72` for the reference. To recreate
the timing patch there, take just `crates/ech_app/src/units/micro_stacks.rs`
from `c1d651d` (visible face accessor), plus
`crates/ech_app/src/timing_capture.rs` and
`tools/command_ux_render_profile.ps1` from `d4c73a9`. The reference blobs
start with `ba00005`, `9940d80` and `7af9a42` respectively. The release
builds used the same Cargo profile and a separate warm target directory.
The first baseline ran from the rendering worktree.

```powershell
cargo build --locked --offline --release -p ech_app --target-dir E:\Project-Echelon\target\pca\profile-build
foreach ($n in 1000,5000,10000,20000) {
    & .\tools\command_ux_render_profile.ps1 -Executable ..\profile-base.exe -OutputDirectory ..\profile-base-$n -MapDirectory E:\Project-Echelon\assets\scenarios\northern_italy -Cases manual -PhysicalUnits $n -ScaleViews -AllowOtherGame -IdleLauncherIds @(19444,27788)
    python tools/analyse_scale_views.py ..\profile-base --counts $n
}
```

The co-resident game and launcher IDs were specific to the initial
baseline. The reported comparison uses a second baseline. Run from the
repository root after copying each release build to its respective name.

```powershell
$env:BEVY_ASSET_ROOT='E:\Project-Echelon'
$root='E:\Project-Echelon\target\pca'
foreach ($n in 1000,5000,10000,20000) {
    foreach ($v in 'base','integrated') {
        & .\tools\command_ux_render_profile.ps1 -Executable "$root/profile-$v.exe" -OutputDirectory "$root/quiet-$v-$n" -MapDirectory 'E:\Project-Echelon\assets\scenarios\northern_italy' -Cases manual -PhysicalUnits $n -ScaleViews
        if (!$?) { exit 1 }
    }
    python tools/analyse_scale_views.py "$root/quiet-base" "$root/quiet-integrated" --counts $n
}
$rows=python tools/analyse_scale_views.py "$root/quiet-base" "$root/quiet-integrated"
if ($LASTEXITCODE) { exit 1 }
$rows | Set-Content -Encoding ascii "docs/evidence/player-command-authority-v1/performance.jsonl"
```

The raw frame CSVs and memory timelines are bundled with the metadata
needed by the checker. After extracting `scale-captures.zip` into
`$root/scale-evidence-check`, the following comparison reproduces the
published JSON rows independently of the game binaries.

```powershell
$rechecked=python tools/analyse_scale_views.py "$root/scale-evidence-check/quiet-base" "$root/scale-evidence-check/quiet-integrated"
if ($LASTEXITCODE -or (Compare-Object $rows $rechecked)) { throw "Packaged evidence mismatch" }
```
