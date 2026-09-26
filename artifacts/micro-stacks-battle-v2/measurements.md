# Project Echelon micro counters and battle window measurements

Measured natively on 25 September 2026. Baseline source: `1daf47ff0acace9253206665082138eec6e2876d`. The baseline was extracted into `target/stack-battle-baseline`; only the identical opt-in measurement harness was added to it. Existing clock and timing-capture source files were unchanged.

The harness uses the Original scenario and the existing real-battle preparation commands: four attacking battalions at `(0, 0)` and two defending battalions at `(1, 0)`, with the remaining scenario units visible nearby. Each case resets the same prepared authoritative state, selected unit, camera (orthographic scale `0.7`), explicit Micro view and combat overlays. The Order of Battle and unit inspector remain open in both cases. Only the battle panel's open state changes within a closed/open pair.

Each case has at least five seconds and 120 frozen warmup frames, followed by its screenshot, at least one second and 30 settling frames, then at least five seconds running through the ordinary clock at Speed 1 (one requested tick/second). AutoNoVsync and continuous presentation are enabled only for this opt-in harness. No build or test work ran concurrently with the native measurement pass. An initial pass with only a fixed frame warmup was rejected after visual QA found unfinished terrain shader startup in its first capture; the delivered full before/after passes use the elapsed-time warmup.

Intermediate after captures exposed footer wrapping, battle-window overlap with the top controls at increased scale, and a crowded-stacks control covering the clock readout. These were corrected and the entire after pass was rerun from the final source. Delivered after captures and measurements correspond to that final pass only.

Frame time is the real inter-frame delta. `Update` wall time includes simulation and presentation work. The CSV's `post_update` interval runs from after Update through the end of PostUpdate: it includes Bevy's intervening SpawnScene schedule, UI update/layout, transforms, visibility and other PostUpdate systems. It is **not isolated UI CPU time**. Both intervals use identical instrumentation before and after. Scenario setup, reference advancement/state comparison, screenshot capture and CSV output are outside the sampled intervals.

All six baseline and all six final after cases advanced exactly five ticks. Their full authoritative `GameState` values equal a clone of the prepared baseline independently advanced five ticks without UI. Thus closed/open and both resolutions/scales have identical authoritative results at the same tick, including combat outcomes. The focused scene-precondition test also checks that all four attackers and two defenders remain active, with the same dense occupancy, through the five-tick sample horizon. This is a bounded verification of these scenes, not a proof for arbitrary interactions.

Requested and actual window sizes matched: 1920×1080 and 1366×768. Existing responsive scaling yields effective scale 1.0 at 1920, 0.75 at 1366 with configured scale 1.0, and 0.9375 at 1366 with configured scale 1.25. The increased scale is 25% above that resolution's default, not an absolute effective scale of 1.25.

Raw per-frame samples and full summaries are in each `before`/`after` folder. PNG captures are lossless conversions of the native PPM screenshots. They show layout; they do not measure performance.

## Commands

Baseline preparation and optimized compilation:

```powershell
git archive --format=zip --output=target/stack-battle-baseline.zip HEAD
Expand-Archive -LiteralPath target/stack-battle-baseline.zip -DestinationPath target/stack-battle-baseline -Force
# Copy the identical battle_probe.rs and battle_probe/performance.rs harness into the archive.
cargo build --release -p ech_app --manifest-path target/stack-battle-baseline/Cargo.toml --target-dir target
```

Reproduce the current optimized pass:

```powershell
cargo clean -p ech_app --release
cargo build --release -p ech_app
$env:ECH_STACK_BATTLE_PROBE = 'E:/Project-Echelon/target/stack-battle-after'
Start-Process -FilePath E:/Project-Echelon/target/release/ech_app.exe -ArgumentList '--scenario=original' -WorkingDirectory E:/Project-Echelon -WindowStyle Hidden -Wait
Remove-Item Env:ECH_STACK_BATTLE_PROBE
```

The shared target initially treated the current application as fresh after compiling the archive. Before any after measurement, `cargo clean -p ech_app --release` removed only generated release outputs for the application package, followed by a current-source rebuild. Its dependency file was checked for the current application source paths. The baseline executable had already been copied to a separate file. Debug/test outputs and source files were preserved.

The actual measurements used `-RedirectStandardOutput` and `-RedirectStandardError` to retain the logs and a copied baseline executable for the before pass. The probe exits after all six cases. Windows reports `AMD64 Family 25 Model 33 Stepping 0, AuthenticAMD` and 24 logical processors through environment metadata. This environment denied detailed CPU/GPU CIM inventory; adapter identity was not inferred.

## Scope and limits

These are short native runs on one machine, with no statistical claim about other hardware, prolonged play or higher speed levels. Throughput is measured against the requested Speed 1 rate; it is not maximum simulation throughput. The complete final repository checks are reported separately. Live pointer/keyboard interaction is not exercised by this capture harness. A separate live interaction attempt was unavailable because Windows capture repeatedly failed with a `SetIsBorderRequired` interface error. Native layout inspection uses application-produced rendered screenshots; handler tests are separate evidence and are not represented as gameplay clicks.

## Final measured results

All frame and schedule times below are milliseconds. These are the complete six-case before/after results; no intermediate after run is included.

| Case | Pass | Frames | Mean | p50 | p95 | p99 |
|---|---|---:|---:|---:|---:|---:|
| 1920 closed | before | 1413 | 3.541 | 3.499 | 4.008 | 4.433 |
| 1920 closed | after | 1409 | 3.551 | 3.471 | 4.334 | 5.076 |
| 1920 open | before | 1313 | 3.810 | 3.712 | 4.628 | 5.500 |
| 1920 open | after | 1281 | 3.906 | 3.776 | 5.117 | 6.091 |
| 1366 closed | before | 1403 | 3.564 | 3.538 | 3.988 | 4.479 |
| 1366 closed | after | 1456 | 3.434 | 3.372 | 4.115 | 4.578 |
| 1366 open | before | 1348 | 3.712 | 3.668 | 4.234 | 4.578 |
| 1366 open | after | 1385 | 3.611 | 3.555 | 4.299 | 4.995 |
| 1366 125% closed | before | 1441 | 3.470 | 3.463 | 3.836 | 4.014 |
| 1366 125% closed | after | 1487 | 3.363 | 3.320 | 3.965 | 4.325 |
| 1366 125% open | before | 1366 | 3.663 | 3.614 | 4.279 | 4.499 |
| 1366 125% open | after | 1504 | 3.327 | 3.306 | 3.822 | 4.052 |

The broad post interval includes SpawnScene and PostUpdate; it is not isolated UI CPU time.

| Case | Pass | Update mean / p95 | Broad post mean / p95 | Ticks / second | State equal |
|---|---|---:|---:|---:|---|
| 1920 closed | before | 0.179 / 0.208 | 1.814 / 2.017 | 0.9994 | true |
| 1920 closed | after | 0.173 / 0.235 | 1.957 / 2.420 | 0.9993 | true |
| 1920 open | before | 0.190 / 0.241 | 1.933 / 2.344 | 0.9994 | true |
| 1920 open | after | 0.184 / 0.270 | 2.039 / 2.671 | 0.9993 | true |
| 1366 closed | before | 0.178 / 0.211 | 1.807 / 2.042 | 1.0000 | true |
| 1366 closed | after | 0.159 / 0.215 | 1.874 / 2.247 | 0.9999 | true |
| 1366 open | before | 0.181 / 0.213 | 1.844 / 2.090 | 0.9993 | true |
| 1366 open | after | 0.162 / 0.210 | 1.871 / 2.265 | 0.9997 | true |
| 1366 125% closed | before | 0.165 / 0.193 | 1.761 / 1.947 | 0.9999 | true |
| 1366 125% closed | after | 0.148 / 0.192 | 1.795 / 2.086 | 0.9998 | true |
| 1366 125% open | before | 0.170 / 0.201 | 1.811 / 2.024 | 0.9993 | true |
| 1366 125% open | after | 0.142 / 0.177 | 1.746 / 1.978 | 0.9992 | true |

All twelve cases advanced five ticks and matched the same directly advanced authoritative reference. Each pass retained constant counts across its six cases: baseline 796 UI nodes / 3,586 entities; after 983 UI nodes / 3,966 entities.

The final 1920 closed/open means are 3.551 / 3.906 ms versus 3.541 / 3.810 ms before. Some lower-resolution cases are faster in this sample, while the 1920 open p95 rises from 4.628 to 5.117 ms. The broad UI-related interval also has mixed changes. These short runs establish measured costs and preserved requested throughput; they do not establish a general performance improvement.

Full precision: [before summary](before/summary.csv), [after summary](after/summary.csv). Every sampled frame: [before frames](before/frames.csv), [after frames](after/frames.csv). The native logs in those folders include the optimized-build flag and every case result.

## Final native visual inspection

All six final after images were inspected. Terrain and unit meshes are fully rendered. The closed views show separate type/count/activity counters and independent battle markers; the attacker stack is four battalions and the defender stack is two. Battle title, terrain banner, side summaries, unit rows/bars and one-line footer controls are readable inside the viewport at both resolutions. At 1366 with 125% configured scale the participant list uses page 1/2; the crowded-stack control occupies a free area above the map and leaves the clock readout clear. Screenshots verify rendering only, not interactive click behavior.

| Capture | Before | After |
|---|---|---|
| 1920 closed | [PNG](before/01-1920-closed.png) | [PNG](after/01-1920-closed.png) |
| 1920 open | [PNG](before/02-1920-open.png) | [PNG](after/02-1920-open.png) |
| 1366 closed | [PNG](before/03-1366-closed.png) | [PNG](after/03-1366-closed.png) |
| 1366 open | [PNG](before/04-1366-open.png) | [PNG](after/04-1366-open.png) |
| 1366, 125% closed | [PNG](before/05-1366-scale125-closed.png) | [PNG](after/05-1366-scale125-closed.png) |
| 1366, 125% open | [PNG](before/06-1366-scale125-open.png) | [PNG](after/06-1366-scale125-open.png) |
