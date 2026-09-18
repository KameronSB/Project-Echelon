# Project Echelon: First Playable Battle V1

Work is on `feat/first-playable-battle-v1`, created from the clean current `main` baseline. Nothing was reset, merged or committed. No dependency or lockfile changes were made. No reference screenshot was available in this conversation; the written attacker/defender layout requirements guided the original styling.

## Systems reused

`Cargo.toml` pins Bevy `=0.19.0`. The existing lock has `bevy_ui`/`bevy_ui_render` 0.19.0 and Bevy ECS/text/render subcrates 0.19.1. The existing retained native Bevy UI is used throughout; there is no egui or added framework. `ui_theme.rs`, `toolbar.rs`, `clock.rs`, `oob_panel.rs`, `operational_ui.rs`, `selection.rs` and `units.rs` remain the existing interface and selection paths.

`ech_sim::ActiveCombat` already represents one local target engagement with stable `CombatId`, participant `UnitId`s, active/reserve/routed/defeated/withdrawn states and retained ended records. UI never groups geographically separate targets by Corps or creates a damage-event marker. `GameState::issue_attack_order`, `finish_combat`, `validate_combat_indexes`, `enter_unit_coordinate`, `retreat_defending_stack` and `advance_victorious_attackers` remain authoritative. Formation execution, manual commitments, Army-to-Corps delegation, failed-contact latches, reserves and frontline updates already existed. See [the detailed command-path findings and validation](first-playable-command-loop.md).

## Reviewable stages

1. **Shared theme and input.** Fully opaque charcoal surfaces, restrained borders and title colors, six distinct button/focus states. Actual panel surfaces opt into press-origin capture through release; untagged empty full-screen containers remain transparent to input. Tab/Shift+Tab navigates enabled visible native buttons, Enter/Space uses their existing action path, and Escape first leaves keyboard focus. Clock, map, camera and authoring shortcuts respect focus. Panels consume scroll before camera zoom. The selection inspector scrolls real content, and toolbar position responds to viewport/UI scaling.
2. **Battle and formation readability.** Reusable draggable battle window with actual faction/formation sections, bounded retained participant row pool, selection/centre controls, page/wheel navigation and full-identity hover details. Existing battle markers keep stable entities, factual counts and overlapping-marker cycling. The unsupported organisation-ratio progress percentage is removed. Results are pinned by default; ended participants are labelled finished, and results never switch to a new fight. Unpinning restores the existing three-second ended-result timeout. Missing units/stats remain unavailable. Existing counters gain a bounded 24-label pool (12 at wide zoom), selected/HQ priority, collision and panel culling, elevation-aware viewport projection and real effective hierarchy. Stack trays use exact unit/INF/HQ counts and bounded paging. OOB rows have fixed matching visual/hit heights, a distinct HQ column and full details on selection.
3. **Command loop.** Two pure-Rust integration tests run a real formation offensive against automated defensive operations, intervene with manual orders during contact, reach natural retreat/capture, maintain indexes and frontage, and march survivors rearward for Organisation recovery. Cancellation changes neither positions nor territory. Posture does not clear failed contact; existing explicit Pause/Resume reactivation preserves protected manual queues. Repeated presentation reads are exactly state-equivalent to an unobserved run. No authoritative mechanics changed.

## Play and inspect

For normal startup, run `cargo run -p ech_app`. For a repeatable local battle:

```powershell
$env:ECH_BATTLE_DEMO = '1'
cargo run -p ech_app
```

The demo stages existing standard-scenario units through legal movement and attack commands, then pauses after one real combat pulse. It retains all formations, stats and combat rules. Inspect the selected Battalion/stack, click the local marker, select an attacker or formation row, and use the existing toolbar. Space resumes; 1-5 choose speed. With the default map tool, right-click gives the selected units a geographic destination; Shift-right-click appends; H clears their movement queue. Formation actions remain Front Line -> draw/Confirm -> Offensive Line -> connected objective/Confirm -> Execute, with existing Pause/Resume/Cancel Execution validation. Keyboard shortcuts require clear UI focus: after Tab navigation, Enter/Space activates the focused button and Escape first clears focus. Drag the battle title bar to move it, scroll its columns to page, and use Centre to return the camera to the engagement. See the [full play sequence](first-playable-command-loop.md#native-battle-demo). Remove the demo variable before ordinary startup.

## Native verification and measurements

Measured on 18 September 2026: AMD Ryzen 9 5900X (12 cores/24 logical processors), AMD Radeon RX 6900 XT (driver 32.0.21043.1005), approximately 32 GB RAM, Windows 10 Pro 10.0.19045. Hardware was read with Windows CIM. Both runs used the same optimized executable, SHA-256 `38611321B17E92E078D724540D67D113D77C72B105518802349EDDBF5CF07D75`. No compiler/test workload ran during measurement; ordinary desktop/background activity was not isolated or instrumented.

The probe uses 120 warm-up frames followed by 300 measured real-time frame intervals per case, continuous Winit updates and `AutoNoVsync`. Each case has 78 units, one actual local battle, a capacity-four selected stack, 612 retained UI nodes (including hidden nodes), and fixed authoritative tick 51. Entity counts are 1,627 with combat overlays off and 1,628 on. Only the **combat** overlay is toggled; the ordinary HUD, counters and stack tray remain visible in both cases. The first three cases have the same state, camera, resolution and UI scale. Screenshot readback occurs after the measured interval, followed by a 30-frame cooldown.

All times are milliseconds. Cells contain **mean / p50 / p95 / p99**. Full precision and actual dimensions/scales/counts are retained in [run 1 CSV](../artifacts/first-playable-battle/frame-times-run1.csv) and [run 2 CSV](../artifacts/first-playable-battle/frame-times-run2.csv).

| Case | Actual UI scale / camera zoom | Run 1 | Run 2 |
| --- | --- | --- | --- |
| 1920x1080, combat overlay off, inspector closed | 1.0 / 0.7 | 3.669 / 3.633 / 4.428 / 4.792 | 3.499 / 3.464 / 3.876 / 4.081 |
| 1920x1080, combat overlay on, inspector closed | 1.0 / 0.7 | 3.163 / 3.147 / 3.559 / 3.718 | 3.526 / 3.492 / 3.957 / 4.141 |
| 1920x1080, inspector open | 1.0 / 0.7 | 3.828 / 3.782 / 4.959 / 5.566 | 3.597 / 3.569 / 3.958 / 4.101 |
| 1366x768, inspector open | 0.75 / 0.7 | 4.284 / 3.526 / 9.909 / 13.281 | 3.580 / 3.573 / 3.890 / 4.189 |
| 1366x768, configured UI scale 1.25 | 0.9375 / 0.7 | 3.394 / 3.333 / 4.118 / 4.452 | 3.708 / 3.669 / 4.296 / 4.469 |
| 1920x1080, wide view, inspector open | 1.0 / 1.8 | 3.351 / 3.314 / 3.825 / 4.051 | 3.654 / 3.614 / 4.261 / 4.593 |

These short sequential samples show visible run-to-run variation: notably the first run's 1366x768 tail and its faster overlay-on interval. They do **not** establish an isolated overlay cost or a performance guarantee. Both complete runs are reported without discarding the slower samples. The retained UI-node count stays constant when opening the inspector.

Both runs logged exact full authoritative-state equality. Disposable cumulative work totals, including scene preparation, were also identical: movement searches 6 / visited nodes 1,986; command-summary child visits 186 / unit visits 265; operational reintegrations 17; combat wakeups 1. All remaining work counters were zero. There was no ongoing simulation or planner workload in this paused measurement.

Real native screenshots from final run 1 were opened and inspected:

- [Overlay off, 1920x1080](../artifacts/first-playable-battle/01-overlay-off.png).
- [Local marker and dense stack, 1920x1080](../artifacts/first-playable-battle/02-overlay-on.png).
- [Attacker/defender inspector, 1920x1080](../artifacts/first-playable-battle/03-inspector-open.png).
- [Responsive inspector, 1366x768](../artifacts/first-playable-battle/04-1366.png).
- [Configured 1.25 UI scale, 1366x768](../artifacts/first-playable-battle/05-1366-scale125.png).
- [Bounded labels at wider zoom, 1920x1080](../artifacts/first-playable-battle/06-wide.png).

The captures cover opaque surfaces over bright raised terrain and the dark map background, mixed-formation combat, long OOB labels, a four-unit stack, open panels and different camera/UI scales. The final inspector, clock, stack tray and command controls remain separated; the marker stays exposed. Selection details scroll when their actual hierarchy exceeds the panel. Pointer/keyboard behavior and drag capture were validated with ECS tests; no physical mouse/keyboard automation was available for a separate manual end-to-end input recording.

## Verification

Executed on the final code:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed. |
| `cargo check --workspace --all-targets` | Passed. |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed; no warnings. |
| `cargo test --workspace --all-targets` | Passed: 379 app + 43 core + 1 mapgen integration + 579 simulation = **1,002 tests**, zero failures. |
| `rustfmt --edition 2024 --check <all 27 include!-referenced .rs paths>` | Passed; paths discovered from literal `include!` calls across `crates`. |
| `git diff --check` | Passed; Git only reported existing CRLF-to-LF normalization notices. |
| `cargo run -p ech_mapgen` | Exit 0; expected existing GIS-not-implemented placeholder. |
| `cargo build --release -p ech_app --target-dir target/playable-release` | Passed. |

The exact included-file formatting invocation was:

```powershell
@'
from pathlib import Path
import re, subprocess
files = sorted({p.parent / item for p in Path('crates').rglob('*.rs') for item in re.findall(r'include!\("([^"\n]+\.rs)"\)', p.read_text(encoding='utf-8'))})
print(f'Checking {len(files)} included Rust files', flush=True)
subprocess.run(['rustfmt', '--edition', '2024', '--check', *map(str, files)], check=True)
'@ | python -
```

Focused suites also passed during implementation: `cargo test -p ech_app combat:: -- --nocapture` (30), `cargo test -p ech_app units::tests -- --nocapture` (19), `cargo test -p ech_app selection::tests -- --nocapture` (36), `cargo test -p ech_app ui_theme::input_tests -- --nocapture` (3), and `cargo test -p ech_sim first_playable -- --nocapture` (2). The full suite above includes their final versions. Regressions cover actual ECS input routing, responsive window anchoring, stable/stale battle selection, participant deduplication and reserves, visibility, manual intervention, retreat/occupation/frontage and exact authoritative-state equality.

Native launch used the optimized executable rather than `cargo run -p ech_app`:

```powershell
$env:ECH_BATTLE_PROBE = '1'
$battleProcess = Start-Process `
  -FilePath 'E:\Project-Echelon\target\playable-release\release\ech_app.exe' `
  -WorkingDirectory 'E:\Project-Echelon' -WindowStyle Hidden -PassThru -Wait `
  -RedirectStandardOutput 'E:\Project-Echelon\target\first-playable-stdout.log' `
  -RedirectStandardError 'E:\Project-Echelon\target\first-playable-stderr.log'
$battleProcess.ExitCode
```

Both final native runs exited 0 and reported `frozen battle authoritative equality: true`. Native screenshots were inspected directly, then losslessly encoded from PPM to PNG with Pillow. Compilation and tests alone are not the basis for the visual findings. Earlier native inspection found a Bevy resource-access conflict, text overflow, layer overlap and resize drift; all were corrected and the final native runs repeated. Tests include the resource-access and resize regressions.

## Boundaries and limitations

No per-battle historical loss ledger or independent approaching-participant roster exists; the inspector explicitly says these are not recorded. Current Strength/Organisation and final participant states are factual, not reconstructed losses. Other formation reserves are not counted as engagement reserves. Default scenario information visibility permits both factions; views respect the existing replaceable faction visibility policy. No win probability, width, supply, tactics or commander bonus is invented.

The native measurement uses a paused standard-size scene and a capacity-four stack, not active planner throughput or a large-world stress test. Frame intervals include the whole application; they are not GPU-only timings. The native demo uses a local attack; the automated formation objective/defence loop is proven separately in simulation tests. There is no strategic AI or scripted winner. The original reference attachment could not be visually compared.

## Changed files

| Files | Purpose |
| --- | --- |
| `README.md` | Demo entry point and battle interaction guide. |
| `crates/ech_app/src/ui_theme.rs` | Shared opaque theme, native-button keyboard focus and press-origin pointer capture. |
| `crates/ech_app/src/ui_theme_input_tests.rs` (new) | Real ECS focus, hidden/disabled controls, empty-root and capture regression tests. |
| `crates/ech_app/src/camera.rs` | Focus requests, scale-aware camera input separation. |
| `crates/ech_app/src/clock.rs` | Themed time controls and keyboard focus rules. |
| `crates/ech_app/src/toolbar.rs` | Visible command-button states, admission-aware focus and responsive placement. |
| `crates/ech_app/src/command_cards.rs` | Pointer-surface registration for occupied cards. |
| `crates/ech_app/src/defensive.rs` | Themed existing controls and panel input isolation. |
| `crates/ech_app/src/frontline.rs`, `crates/ech_app/src/offensive.rs` | Authoring shortcuts respect UI keyboard focus. |
| `crates/ech_app/src/combat.rs` | Stable local markers, supported cached summaries, participant highlighting, cleanup and regressions. |
| `crates/ech_app/src/combat/inspector.rs` (new) | Retained movable/responsive battle window, grouped rows, scope-aware tooltips and existing selection actions. |
| `crates/ech_app/src/units.rs` | Bounded counter identity labels, hierarchy tooltip, collision/camera culling. |
| `crates/ech_app/src/selection.rs` | Exact stack summaries, paging, placement and shared pointer capture. |
| `crates/ech_app/src/oob_panel.rs` | Opaque fixed-height rows, bounded long labels, HQ action column and input isolation. |
| `crates/ech_app/src/operational_ui.rs` | Scrollable selection details and real effective hierarchy. |
| `crates/ech_app/src/battle_probe.rs` (new), `crates/ech_app/src/main.rs` | Opt-in legal-command demo, native capture/measurement probe and plugin wiring. |
| `crates/ech_sim/src/state/first_playable_battle_tests.rs` (new), `crates/ech_sim/src/state.rs` | Command-loop regression tests and test-only module inclusion; no mechanics changed. |
| `docs/first-playable-command-loop.md` (new) | Existing command-path findings, deterministic outcome and exact play/probe protocol. |
| `docs/first-playable-battle-v1.md` (new) | This implementation and verification report. |
| `artifacts/first-playable-battle/` (new) | Six native PNG screenshots and two CSV measurement runs, listed above. |
