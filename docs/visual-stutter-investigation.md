# Project Echelon: visual stutter and clock batching

Investigation date: 23 September 2026. The reported Northern Italy session was
running at Speed 3 and had reached September 1935. Its existing process was left
untouched; no restart, reset, command injection, save, or replay was performed.

## Findings and limits

The observed process was PID 24164, started at 22:31:29 local time, executable
`E:\Project-Echelon\target\debug\ech_app.exe`, command line
`"target\debug\ech_app.exe"`. Cargo has no custom optimisation profile. This is
the development build, not evidence that development compilation is the sole
cause. Its inherited probe settings and live UI state could not be inspected.
The investigation shell had `RUST_LOG=warn` and no `ECH_*` overrides; that does
not establish the existing process's environment.
The original debug process no longer appeared in the process list before the
separate release launch. No action in this investigation terminated it; whether
it was closed or exited is unknown.

Host: Windows 10 Pro 10.0.19045, AMD Ryzen 9 5900X (12 cores / 24 logical CPUs),
AMD Radeon RX 6900 XT, driver 32.0.21043.1005, 33,498,104 KiB visible RAM,
1920x1080 desktop. Desktop resolution is not necessarily the game's client
resolution. The fresh scenario has 78 units (34 combat Battalions and five
physical HQs per side); the advanced session's current counts are unknown.

**Clock mechanism:** `clock.rs` maps speeds 1–5 to 1, 4, 12, 32, 96 ticks per
second. Every authoritative tick is 15 minutes. The driver runs in `Update`,
loops over all due ticks sequentially, and immediately updates the clock text
once after the batch. There is no separate clock-refresh timer and no project
`FixedUpdate` simulation driver. Three ticks before a display update therefore
produce a 45-minute jump without skipping any authoritative tick IDs.

The driver consumes generic Bevy `Time`, which the locked `bevy_time` 0.19.1
sets from `Time<Virtual>`. The default virtual maximum delta is 250 ms and the
project does not override it. At Speed 3, a real frame of 250 ms or longer
supplies three ticks to the driver. **Longer stalls lose real elapsed time at
this upstream clamp.** The game then retains only a tiny fractional accumulator;
absence of game backlog cannot establish that the requested wall-clock rate
was achieved. This is a verified mechanism consistent with the report, not a
measurement of that session's actual frame times.

The project separately caps a batch at 96 ticks and retains at most two seconds
of accumulator after processing. It discards excess above that ceiling. Under
the default 250 ms virtual clamp, ordinary frames do not reach those limits.
Queued gameplay commands are applied in insertion order in `PreUpdate`, before
the tick batch. Commands collected by later UI systems apply at the next frame
boundary. These policies have not been changed.

**Stutter cause remains unmeasured.** The Windows Computer Use helper failed
with `Computer Use native pipe is unavailable` / OS error 2, including after a
session reset. No live September capture or controlled running-play comparison
was obtained through it. Screenshots and tests are not performance evidence.
Do not attribute the stutter to macro summaries, AI, the clock, or the debug
profile on this evidence alone.

The first `cargo build --release -p ech_app --locked` exposed a release-only
compile failure: an always-compiled opt-in battle probe called
`verification_frontage`, which was gated to test/debug builds. Removing that
single guard makes the existing helper available to its existing caller. It
does not activate the probe or change normal gameplay.

## Obtained native sample

Launching the executable directly worked despite unavailable desktop control.
One automatic, fresh **paused** capture was obtained, with normal rendering and
no screenshot/demo probes. This is not a running-play reproduction or a
before/after stutter comparison. No performance correction was made.

- Executable: `E:\Project-Echelon\target\release\ech_app.exe`, release optimised,
  debug assertions off; `--scenario=italy`.
- Radeon RX 6900 XT / Vulkan, AMD driver reports 26.2.2; Fifo present mode.
- 1920x1080 physical client resolution, scale factor 1.5, window focused at both
  sample boundaries. Normal startup camera: orthographic scale 1, fixed vertical
  viewport 44; Auto resolved to Micro, breakdown closed, terrain tint on.
- 2,230 cells, 78 units, tick 0 throughout; no simulation activity.
- 9,564 analysed frames / 59.992 seconds, excluding the setup frame and its
  following interval. No builds/tests were run during the capture.

| Observation | Median | p95 | p99 | Maximum |
|---|---:|---:|---:|---:|
| Bevy real-frame delta | 6.246 ms | 6.562 ms | 7.070 ms | 15.629 ms |
| First-to-First wall interval | 6.244 ms | 6.598 ms | 7.115 ms | 25.648 ms |
| Measured First-to-Last main-world span | 1.813 ms | 2.054 ms | 2.739 ms | 4.386 ms |

Zero real-frame stalls >=100 ms, zero ticks, requested/achieved rate both zero,
zero backlog and zero clamp discard. There are no per-tick or clock-change
samples while paused. Macro cache generation remained 1. These measurements do
not rank expensive systems and cannot establish that the reported stutter is
resolved. Speed 1/3, forced Micro/Macro at matching camera position, breakdown
open/closed, and advanced-state comparisons remain outstanding.

Local raw evidence (ignored by Git):
`logs/timing/ech-timing-12232-1790201569575470300.csv`, its `.txt` metadata,
`logs/stutter-timing-summary.txt`, and `logs/stutter-native.stderr.log`.
The fresh capture process was stopped after its complete file flush; this was
the newly launched release process, not the original debug session.

## Small local capture procedure

Keep the reported session open. This instrumentation cannot attach to an already
running executable. Do not discard that session merely to collect a fresh sample.
For accurate comparisons, avoid running another active game or a compiler during
the measurement. Pause the preserved session before measuring the separate build.

Build from the repository root:

```powershell
cargo build --release -p ech_app --locked
# Inspect these first; retain the settings in your reproduction notes.
Get-ChildItem Env: | Where-Object Name -Match '^(ECH_|RUST_LOG|WGPU_|BEVY_)'
$env:ECH_TIMING_CAPTURE = 'E:\Project-Echelon\logs\timing'
$env:RUST_LOG = 'warn,bevy_render::renderer=info'
& .\target\release\ech_app.exe --scenario=italy
```

Use ordinary gameplay with all screenshot/demo/probe variables absent, especially
`ECH_OVERVIEW_CAPTURE`, `ECH_BATTLE_PROBE`, `ECH_BATTLE_DEMO`, `ECH_OOB_PROBE`,
`ECH_UNIT_DUTY_PROBE`, `ECH_COHERENT_RESERVE_PROBE`, `ECH_SCENARIO_PROBE`, and the
command/defence UI probes. Record the GPU adapter/backend logged at startup.
Keep the usual VSync, window focus, resolution, camera, faction visibility,
terrain tint, selections, panels and F3 overlay identical between cases.

With capture enabled, **F11** starts a sample; F11 again stops it. A sample
automatically ends after 60 seconds or 20,000 frames. It writes a uniquely named
CSV and metadata file only after recording stops. Do not close the app during
recording. Allow loading/shader warmup to finish, then record 30–60 seconds per
case. Starting/stopping the capture does not pause or otherwise control gameplay.
`ECH_TIMING_AUTOSTART=1` starts one sample after five seconds in gameplay, without
changing pause/speed or issuing commands; this produced the paused sample above.
Leave it unset for manual comparisons.

Use this small matrix at the **same camera position**:

| Case | Clock | View | Macro breakdown |
|---|---|---|---|
| A | Paused | Forced Micro | Closed |
| B | Speed 1 | Forced Micro | Closed |
| C | Speed 3 | Forced Micro | Closed |
| D | Speed 3 | Forced Macro | Closed |
| E | Speed 3 | Forced Macro | Open |

Repeat A/C/D/E in a comparable advanced, active session, recording the tick,
unit count, frontlines, active battles, commands and elapsed real time. A freshly
advanced idle calendar is not equivalent to the September battlefield. Without
save/replay, repeated live cases progress through different states; bracket
comparisons (C/D/C) and describe that limitation instead of claiming identical
workloads. Do not fast-forward by altering tick duration or disabling operations.
Record each filename and its case label, including breakdown open/closed.

```powershell
python tools/analyse_timing_capture.py logs/timing/<capture>.csv
Remove-Item Env:ECH_TIMING_CAPTURE
```

The CSV records real/virtual deltas, First-to-First wall interval,
First-to-Last schedule wall time, tick IDs and individual tick durations, batch
time, tick count, speed/pause, retained accumulator and whole-tick backlog,
virtual-time deficit, accumulator ceiling discard, and actual clock text-change
interval. Metadata records executable/build mode, camera/window and scenario
counts plus read-only solver work observations. Requested/achieved rates and
median/p95/p99/max are calculated offline. Main-world frames are not necessarily
GPU-presented frames; First-to-Last excludes render-world work and presentation
waits, and can include CPU scheduling delays. Real delta describes the previous
interval, while batch time describes the current frame. First clock change has
no preceding interval. File writing occurs outside the completed sample.
The analyser excludes the initial setup frame and the following interval, which
can contain setup work. Use steady pause/speed settings throughout each capture.

## Finding the expensive systems

The lightweight CSV separates tick cost from the rest of the frame; it does not
rank every ECS system or measure GPU latency. If ticks are expensive, correlate
with existing work counters for frontline projections, defensive reconsideration,
movement searches/nodes, HQ solves, offensive work, and retries. Diagnostic reads
must not run solvers. If ticks are cheap, profile presentation/UI and render work.

Windows Performance Recorder is available on the inspected machine and reports
CPU and GPU profiles. An optional native CPU/GPU capture can preserve the existing
session without restarting it (run from an elevated local terminal):

```powershell
wpr -status
# Only start if no other recording is active.
wpr -start CPU -start GPU -filemode
# Reproduce the stall in the existing session for 30–60 seconds.
wpr -stop E:\Project-Echelon\logs\timing-stutter.etl
```

Use Windows Performance Analyzer to correlate presents and sampled CPU stacks
by process and thread. WPA was not available to this investigation. Existing
debug app PDBs are disabled by `build.rs`, so the old process may lack usable
function symbols. For a new symbolised optimised capture use
`$env:ECH_APP_PDB='1'` and `$env:CARGO_PROFILE_RELEASE_DEBUG='1'` before building,
then retain the matching EXE/PDB. This may encounter the documented MSVC PDB size
limit; it does not require a dependency change. Restore those overrides afterward.

Candidate paths to measure, **not demonstrated causes**:

- Simulation: `advance_one_tick_detailed` stages for frontage, defence,
  offensives, HQ positioning, movement, destination retries, and combat.
- Presentation: macro cache refresh versus `macro_overview_ui::update`,
  `oob_panel::update_browser`, `operational_ui::update_summary_cache`,
  `units::update_counter_labels`, and frontline/control/route mesh rebuilds.
- Bevy: text measurement/layout, asset preparation, render/present waits.

Macro aggregation already has revision keys independent of camera motion.
Some hidden-label/widget paths still rewrite presentation components, but code
inspection alone cannot quantify their cost. Bevy Chrome tracing was considered;
its optional dependencies are absent from the current lock/cache, so this task
does not enable it or change dependencies.

No clock animation, tick skipping, simulation scheduling change, AI reduction,
threading change, or speculative cache optimisation is part of this investigation.

## Verification and changed files

Executed checks:

| Command | Result |
|---|---|
| `cargo build --release -p ech_app --locked` | Initially failed on the existing helper guard; passed after its removal, and passed again with capture instrumentation |
| `cargo fmt --all` | Passed |
| `cargo fmt --all -- --check` | Initially found formatting in the new hooks; passed after formatting |
| `rustfmt --edition 2024 --check $includedPaths` | Passed for all 29 include-loaded Rust files; discovery command below |
| `cargo check --workspace --all-targets` | Passed after final Rust edits |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | Passed: 421 app, 53 core, 1 mapgen integration, 603 sim tests |
| `cargo test -p ech_app native_time_ -- --nocapture` | Passed, 2 focused regressions; also rerun within the final suite |
| `cargo test -p ech_app timing_capture -- --nocapture` | Passed, 2 focused capture tests |
| `python tools/analyse_timing_capture.py logs/timing/ech-timing-12232-1790201569575470300.csv` | Passed against the completed native CSV |
| `git diff --check` | Passed |

Include-file discovery used before the direct formatter check:

```powershell
$includedPaths = rg -n --no-heading 'include!\(' crates | ForEach-Object {
    if ($_ -match '^([^:]+):[0-9]+:.*include!\("([^"]+)"\)') {
        Join-Path (Split-Path $Matches[1]) $Matches[2]
    }
}
rustfmt --edition 2024 --check $includedPaths
```

The native run used `ECH_TIMING_CAPTURE`, `ECH_TIMING_AUTOSTART=1`, and
`RUST_LOG=warn,bevy_render::renderer=info` with
`target\release\ech_app.exe --scenario=italy`. It captured successfully and was
then intentionally stopped (process exit -1), not treated as a successful natural
application exit. Full check outputs are in `logs/stutter-check.log`,
`logs/stutter-clippy.log`, `logs/stutter-workspace-tests.log`,
`logs/stutter-clock-tests.log`, and `logs/stutter-release-build.log`.

Changed source/document files:

- `crates/ech_app/src/clock.rs`: opt-in timing hooks and native-time/state-equivalence regressions.
- `crates/ech_app/src/timing_capture.rs`: bounded buffered observations and focused tests.
- `crates/ech_app/src/main.rs`: register the opt-in capture plugin.
- `crates/ech_app/src/frontline/army_sectors.rs`: remove the incompatible helper compile guard.
- `tools/analyse_timing_capture.py`: offline CSV statistics, tick accounting and stall summary.
- `docs/visual-stutter-investigation.md`: findings, sample, limitations and local procedure.

No dependencies, assets, simulation rules, tick duration, speed mapping, command
ordering, or existing gameplay controls were changed. No commit or reset was made.
