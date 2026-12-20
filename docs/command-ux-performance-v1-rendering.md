# Command UX and Performance V1 - Presentation measurements

Specialist D audited the Bevy application's production ECS schedules, retained counter widgets, source caches, spatial hit geometry, generated layers, layout and render paths. This report covers the isolated presentation optimization. The parent report covers the command UX, frontline artwork, native input acceptance, pure simulation optimization and final integrated measurements.

## Environment and method

The reference checkout is `79647c9` (merged Formation Movement V1.2). Measurements use Rust 1.98.0 release builds, Bevy 0.20.0, Windows x86-64, AMD Ryzen 9 5900X (12 cores / 24 logical processors), AMD Radeon RX 6900 XT (Windows driver 32.0.21043.1005), and the installed V3 package with map SHA-256 `3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c`. Frequency and scheduling remain under the OS. This is a desktop measurement on one graphics configuration.

The release app instruments the regular First-to-Last main-world schedule, Update and the interval following Update through PostUpdate. The inter-frame stopwatch measures actual elapsed wall time between First boundaries. Main-world timings include native layout, transforms and visibility, and exclude pipelined GPU completion. The existing clock driver's individual tick samples, backlog and delivered ticks remain available. No geometry, unit count, gameplay rule, command admission, or rendering quality is reduced in the benchmark. The profile path uses ordinary simulation and renderer entry points. Timing metadata records exact canonical authority digests at both boundaries outside the per-tick stopwatch.

- The fixed room route warms the production renderer for five seconds. At 1920 x 1080 and effective scale 1 with `AutoNoVsync`, it records 600 frames. The phases are 120 idle tactical frames, 120 camera pans, 120 whole-browser query frames, then 240 ordinary ticks at Speed 4. The driver receives the same synthetic 31.25 ms elapsed input for each frame. Its wall-clock performance comes from the independent stopwatch. This controlled tick workload permits direct comparison of the exact start/end digest, 240 delivered ticks and authority consumed.
- Free Play cases are the ordinary manual sandbox, the existing Milan review at tick 102, and the existing two-pocket review at tick 89. They retain identical imported terrain, scenario data and initial command streams. Panning and browsing stay client-local.
- The existing dense battle route uses a prepared four-attacker/two-defender battle at Speed 1 with ordinary real-time input. Six combinations cover 1920 x 1080 panel closed/open, 1366 x 768 panel closed/open and 1366 x 768 scale 1.25 panel closed/open. Each case warms for at least 5 s/120 frames, captures an image, settles at least 1 s/30 frames, and records five seconds of real play. It checks equality with the independently advanced simulation after five ticks.
- `ECH_TIMING_RENDER_DIAGNOSTICS=1` enables Bevy's render diagnostic plugin for separate runs. It observes actual CPU/GPU elapsed per render pass, vertex/fragment shader invocations and clipper output primitives. The latest render observation can repeat on adjacent main-world frames because queries are asynchronously read back. Those observations do not establish individual draw-call counts or present latency.
- The counter layer counts image asset writes, pixel payload and cloned pixel bytes. These are direct application-level observables of full image buffer clones and requested asset updates. Other allocator calls, GPU staging allocations and actual driver upload bytes are outside these counters. The process sampler measures cumulative process CPU milliseconds and working-set / private byte peaks approximately every 20 ms across loading, warmup, sampling and teardown. It can miss shorter memory spikes.
- The separate optimized worker compiles the production `bounded_local_presences` function and helpers with `rustc -C opt-level=3`, linking the release project coordinate/identity libraries. Distributed scenes contain 1k/5k/10k/20k Battalions across 25 occupied cells per 100-unit local owner. Dispersed scenes contain one effective owner or unassigned group with 250/500/1000 occupied cells. Each sample validates the ordered component/coordinate/member digest. These are algorithm measurements, with other runtime costs captured by the native and simulation benchmarks.

The first native launch of the instrumented detached reference executable could not load V3 because the native asset resolver uses the compile-time checkout location. The attempt was terminated before timing began. A junction was created at that checkout's expected `map-generation/output/northern-italy-v3` to the existing installed package, whose SHA-256 was checked. The fresh rerun loaded the validated map and logged the correct canonical package hash. The failed launch is excluded from the valid observations.

## Findings and changes

The audit found existing revision and visibility guards on generated meshes, macro aggregation, counter highlighting, OOB browsing, retained widgets and authoritative diagnostics. Counter slot placement already uses screen-space spatial bins. The dominant native path cost included main-world PostUpdate/layout and simulation ticks. Three actionable presentation costs were measured.

1. A wide local formation presence chose each seed by rescanning every remaining cell against every other remaining cell. One widely dispersed 1,000-cell owner took a median 835.4995 ms. The radius-two index maintains a stable descending member score and ascending exact coordinate order. When cells leave a component, only existing scores in their 19-cell neighborhoods change. The compact path retains the previous algorithm for at most 32 occupied cells. Negative and partial extreme integer boundaries retain exact representable cell membership. The deterministic reference test compares 64 varied layouts and the focused worker compares the actual ordered component output digest.
2. The tactical cache rebuilt and cloned every local entry when any source fact changed. The dirty block merge updates only changed occupied coordinate/faction groups and moves unchanged descriptions/member sets in canonical order through reusable buffers. A differential test compares retained cache rows with a fresh full rebuild through order admission and movement. The presentation query consumes the simulation specialist's compact passive reserve status view, avoiding detailed reason strings and HQ diagnostics in every observed Battalion. Existing authority/invalidation and combat revision rules still determine which facts must be inspected.
3. Full-resolution RGBA assets were cloned and layout components rewritten after every change in counter basis-point readiness. Native Milan and dual running phases requested 170.059 MiB and 312.283 MiB of cloned image data respectively, and pan alone requested 41.787 MiB and 98.542 MiB. The image key now uses the exact same 4x raster endpoint pixel, retaining full precision in underlying readiness and hover/inspector details. Readiness-only pixel changes repaint existing tracks and selection corners in the existing `Image` buffer and asset handle. Template changes still produce an updated image. Size, font and image references are updated only when they differ. The pixel-equivalence test compares compact/ordinary and selected/non-selected incremental images with freshly generated images, asserts stable asset handle and zero clone bytes for reused readiness updates.

## Verification commands

The project uses its pinned dependency graph offline. The isolated reference and candidate app commands are:

```powershell
$root = Join-Path $env:TEMP 'ech-cux1-79647c9'
$env:CARGO_TARGET_DIR = "$root/d-build"
$env:ECH_V3_ASSET_DIR = 'E:/Project-Echelon/map-generation/output/northern-italy-v3'
Set-Location "$root/d"
cargo +1.98.0 build -p ech_app --release --offline
cargo +1.98.0 fmt --all
```

For independent reproduction, the instrumentation-only [reference patch](evidence/command-ux-performance-v1/render/reference-instrumentation.patch) was reconstructed from the before-build edits and verified with `git apply --check` against the exact 79647c9 source files. Apply it in a detached 79647c9 checkout, expose the installed V3 package at that checkout's standard asset location, then run `cargo +1.98.0 fmt --all` and the release build command. The initial reference build included the timing capture instrumentation, macro/micro source timer fields and image write counters before the optimization. Its exact binary SHA-256 was `2fcf8527d72d43ae367ebe81e38841bf436199b12ee5e292cfff3e91eb0d476b`. The standalone worker is built with the production source at the indicated revision, before and after the score-index change:

```powershell
python tools/command_ux_local_presence_profile.py crates/ech_app/src/macro_units.rs `
    "$root/d-build/release/deps" "$root/d-hotspot-before"
& "$root/d-hotspot-before/local_presence_worker.exe" |
    Tee-Object -FilePath "$root/d-hotspot-before/baseline-a.csv"
```

The native reference and separate render query route:

```powershell
& tools/command_ux_render_profile.ps1 -Executable "$root/d-baseline.exe" `
    -OutputDirectory "$root/d-native-before-b" -MapDirectory $env:ECH_V3_ASSET_DIR
& tools/command_ux_render_profile.ps1 -Executable "$root/d-baseline.exe" `
    -OutputDirectory "$root/d-native-before-gpu" -MapDirectory $env:ECH_V3_ASSET_DIR `
    -Cases @('manual','dual') -RenderDiagnostics
```

The runner isolates each save directory and HUD preference directory, checks for competing cargo/rustc and its own game executable, samples the process, and retains the actual native screenshots from the battle route. The analyzer checks each fixed workload's complete frame sequence, exact tick count and start/end digests before reporting median / nearest-rank p95 / nearest-rank p99 / maximum. To compare captures:

```powershell
python tools/analyse_command_ux_render_profile.py "$root/d-native-before-b" "$root/d-native-before-gpu"
```

The baseline release build passed (3m 26s), including existing warnings emitted by the unmodified runtime probes. All three valid 600-frame baseline Free Play cases and the six 5-tick dense battle cases completed. The separately instrumented GPU cases also completed. Full workspace verification and final integrated acceptance are coordinated in the parent report.

The candidate build also passed. Independent specialist A reviewed the implementation and found that an initial helper extraction altered the selected-counter corners. The corrected helper restored the original opposite L-corner extents, added an independent pixel fixture, and the corrected release app rebuilt in 1m 30s. Its SHA-256 is `94915dfdee47f56342241ca62506368bdcdcdc42aab06f995db179ee101d710b`. All six corresponding native reference and isolated-candidate frozen PPM screenshots are byte-identical in each of the two paired runs, as recorded in `battle-native-pixel-hashes.csv`. The isolated candidate includes the simulation specialist's passive reserve query only; the remaining simulation optimization and UX integration are measured by the lead.

[Native dense battle image](evidence/command-ux-performance-v1/render/battle-1920-open-identical.png) is the common byte-identical frozen screenshot converted losslessly from the production-renderer P6 RGB output. [Pixel SHA-256 manifest](evidence/command-ux-performance-v1/render/battle-native-pixel-hashes.csv) records all six cases.

## Actual native render diagnostics

The separate GPU-query pair returned the following medians and p95 measurements (milliseconds).

| Workload and pass | Reference median / p95 | Candidate median / p95 |
| --- | ---: | ---: |
| Manual, UI GPU | 0.034 / 0.037 | 0.034 / 0.038 |
| Manual, UI render CPU | 0.053 / 0.083 | 0.049 / 0.072 |
| Manual, opaque 3D GPU | 0.192 / 0.202 | 0.192 / 0.202 |
| Dual, UI GPU | 0.041 / 0.052 | 0.042 / 0.054 |
| Dual, UI render CPU | 0.051 / 0.082 | 0.053 / 0.080 |
| Dual, opaque 3D GPU | 0.195 / 0.199 | 0.196 / 0.199 |

The actual UI vertex shader / clipper output / fragment shader p95 values match across both revisions, 7,830 / 3,392 / 2,195,532 for manual and 11,668 / 5,078 / 3,272,348 for dual. Opaque 3D vertex and converted primitive counts also match. Draw call count was unavailable from the existing native render diagnostics; shader invocations, clipped primitives and pass elapsed times are the separate measured renderer observations. The selected pilot frame is desktop-CPU dominated, with the GPU passes substantially below total main-world schedule wall time. GPU and CPU pipeline stages are asynchronous and their elapsed times overlap.

## Local-presence release hotspot, ABBA comparison

The reference and candidate worker process each runs three timed repetitions per workload. The order was reference A, candidate A, candidate B, reference B, with other work excluded from each timing interval. Every component, coordinate and ordered member digest matches in all 12 repetitions for every case. The entries below are median milliseconds.

| Case | Pair A, reference -> candidate | Pair B, reference -> candidate |
| --- | ---: | ---: |
| distributed-1000 | 0.0909 -> 0.0688 | 0.0663 -> 0.0629 |
| distributed-5000 | 0.3152 -> 0.3004 | 0.3433 -> 0.3044 |
| distributed-10000 | 0.6828 -> 0.6775 | 0.8528 -> 0.6971 |
| distributed-20000 | 1.4886 -> 1.5411 | 1.5298 -> 1.5179 |
| dispersed-250 | 13.4827 -> 0.1921 | 17.1099 -> 0.1928 |
| dispersed-500 | 103.8797 -> 0.4039 | 109.5650 -> 0.4821 |
| dispersed-1000 | 835.4995 -> 0.9279 | 827.0304 -> 0.9690 |

The dispersed 1,000-cell case improves by approximately 900x and 854x in the two pairs. The distributed 20,000-Battalion case retains the compact path and changes by approximately +3.5% and -0.8% across the two pairs. This large algorithm-specific gain addresses a worst-case map summary cost that grows with the number of disconnected occupied cells under one effective owner. Typical small owner rosters preserve their existing cost. Whole-renderer and simulation performance are measured separately.

## Native frame distributions, ABBA comparison

All four quiet native runs completed with exact matching authority start/end digests and 240 ordinary ticks in every fixed Free Play case. Every dense battle case delivered five real-time ticks at Speed 1 and passed its equality check. Both benchmark pairs use the same hardware, settings, camera/room inputs, starting snapshots and application entry points. The first valid reference precedes the first candidate. The reverse pair runs candidate then reference. The inter-frame values below are median / p95 / p99 / maximum milliseconds, with reference on the left of each arrow.

| Fixed Free Play phase | Pair A, reference -> candidate | Pair B, reference -> candidate |
| --- | ---: | ---: |
| manual, idle | 3.957/4.557/5.264/5.971 -> 4.210/4.957/5.504/8.447 | 4.653/5.576/6.099/8.158 -> 4.490/5.347/5.983/6.708 |
| manual, pan | 4.645/5.428/5.761/6.411 -> 4.752/6.227/6.967/7.762 | 5.248/5.764/6.027/6.406 -> 5.265/6.391/7.184/7.250 |
| manual, browser | 4.198/5.165/5.775/6.182 -> 4.182/5.167/5.655/6.527 | 4.508/5.720/6.250/6.787 -> 4.812/5.822/6.224/7.587 |
| manual, running | 4.657/6.720/7.964/8.785 -> 5.176/7.796/10.046/11.768 | 4.943/5.829/6.246/7.056 -> 5.733/7.751/8.989/19.989 |
| milan, idle | 4.349/5.034/5.317/9.772 -> 4.443/5.327/6.185/10.392 | 4.748/7.117/8.314/9.555 -> 5.416/6.387/6.985/9.686 |
| milan, pan | 4.761/6.351/7.367/7.634 -> 5.090/6.952/7.722/7.985 | 5.295/7.405/8.211/9.306 -> 4.926/6.895/8.016/8.547 |
| milan, browser | 4.342/5.236/6.060/7.541 -> 4.620/7.130/8.866/9.208 | 4.703/5.867/6.347/7.689 -> 4.550/5.568/6.436/7.242 |
| milan, running | 7.045/14.182/16.664/17.648 -> 7.799/14.841/17.461/19.029 | 7.390/14.361/17.240/18.667 -> 7.213/14.385/16.540/18.984 |
| dual, idle | 4.228/7.379/8.059/12.947 -> 4.444/5.202/5.545/6.783 | 4.396/5.372/6.229/9.222 -> 4.307/5.040/5.437/8.414 |
| dual, pan | 5.059/6.828/7.072/7.322 -> 4.955/6.865/7.267/7.631 | 5.050/7.478/7.875/9.162 -> 5.038/6.957/7.263/7.325 |
| dual, browser | 4.382/5.280/6.474/6.960 -> 4.913/6.086/6.469/7.216 | 4.525/5.741/6.271/7.116 -> 5.153/7.493/8.547/9.001 |
| dual, running | 8.525/13.728/16.134/16.677 -> 8.685/14.173/17.805/23.191 | 8.836/14.364/16.891/18.846 -> 10.472/17.926/21.549/24.235 |

| Dense active battle | Pair A, reference -> candidate | Pair B, reference -> candidate |
| --- | ---: | ---: |
| 01-1920-closed | 4.414/5.551/6.687/10.358 -> 4.473/5.599/7.533/10.883 | 4.761/6.769/8.691/9.580 -> 4.446/6.102/7.655/18.042 |
| 02-1920-open | 4.464/5.473/5.901/6.753 -> 4.450/5.514/7.181/9.961 | 5.544/7.584/8.887/9.707 -> 4.784/6.506/7.969/9.852 |
| 03-1366-closed | 4.204/5.160/6.563/7.979 -> 4.476/6.004/8.618/11.778 | 5.370/7.670/9.858/20.838 -> 4.784/6.731/8.380/12.681 |
| 04-1366-open | 4.282/5.571/7.348/12.065 -> 5.464/7.097/8.084/9.387 | 5.371/9.031/12.843/14.708 -> 4.838/6.617/7.926/10.103 |
| 05-1366-scale125-closed | 4.194/5.395/6.457/8.814 -> 4.532/5.984/7.494/9.642 | 5.101/6.738/7.610/9.199 -> 4.172/5.243/6.065/7.245 |
| 06-1366-scale125-open | 4.246/5.458/7.699/16.189 -> 4.543/5.809/6.916/19.293 | 4.460/5.564/6.260/15.709 -> 4.853/6.653/8.076/20.048 |

The non-GPU native room p95 increases repeat for manual pan (+14.7%, +10.9%), manual running (+16.0%, +33.0%) and dual browser (+15.3%, +30.5%). Dual running p95 increases +3.2% and +24.8%; the candidate reverse maximum reaches 24.235 ms. Milan running p95 increases +4.6% and +0.2%. Five dense battle cases have improved p95 in the reverse pair, with the 1366 scale-1.25 open case increasing +6.4% and +19.6%. The separate GPU-query pair sees manual running p95 improve (7.045 to 5.546 ms) and dual stay similar (14.232 to 14.107 ms). These samples do not establish a general frame-time improvement. Repeatable slower manual/dual room tails are a performance acceptance risk for the integrated build. The retained source-cache work falls and exact visual/authority outputs hold, while unchanged projection/tick stages and whole-process CPU time also vary across runs. Attribution of the full-frame differences remains uncertain. The lead provides the final integrated native measurement.

## Counter layer work and process memory

The aggregate source refresh time below sums the 240 running frames (milliseconds). All ordinary room workloads have identical observed source visit counts across revisions. Reserve status removes unnecessary detailed allocations in those reads, and the dirty-block merge avoids rebuilding clean row contents. Existing conservative authority invalidation still scans 18,720 facts in the manual workload.

| Workload | Pair A micro cache ms, ref -> candidate | Pair B micro cache ms, ref -> candidate | Image pixel payload MiB, ref -> candidate | Cloned pixel MiB, ref -> candidate |
| --- | ---: | ---: | ---: | ---: |
| manual | 39.763 -> 28.826 | 33.532 -> 30.242 | 0.000 -> 0.000 | 0.000 -> 0.000 |
| milan | 34.298 -> 13.571 | 34.300 -> 14.019 | 170.059 -> 169.454 | 170.059 -> 111.186 |
| dual | 32.707 -> 10.831 | 33.022 -> 13.285 | 312.283 -> 312.283 | 312.283 -> 239.839 |

Milan's running image writes decrease from 1,464 to 1,459; dual retains 2,639. The actual number of requested uploads therefore stays similar. Application pixel-buffer clone volume declines by 34.6% and 23.2% respectively in both pairs. The in-place update reuses the existing asset and allocation, so bytes still sent through Bevy extraction remain outside the cloned-byte reduction. Panning performs similar upload work because viewport slots are recycled.

| Case | Pair A CPU s, ref -> candidate | Pair B CPU s, ref -> candidate | Pair A sampled working/private MiB | Pair B sampled working/private MiB |
| --- | ---: | ---: | ---: | ---: |
| manual | 24.98 -> 25.50 | 25.55 -> 25.58 | 694.9/1089.6 -> 692.9/1088.9 | 738.3/1075.4 -> 738.6/1078.6 |
| milan | 27.86 -> 28.30 | 27.67 -> 28.22 | 729.0/1120.6 -> 703.6/1104.4 | 802.0/1131.7 -> 708.0/1106.6 |
| dual | 27.78 -> 28.50 | 27.30 -> 29.14 | 730.8/1125.3 -> 707.4/1108.4 | 777.9/1109.0 -> 796.9/1125.8 |
| battle | 226.83 -> 225.98 | 215.70 -> 223.17 | 719.0/1130.6 -> 712.3/1118.6 | 729.6/1113.8 -> 774.4/1116.6 |

Milan sampled private peak falls by 16.2 and 25.1 MiB. Dual and battle memory move in both directions across repeated pairs. The process samples include warmup, assets and teardown, with CPU milliseconds accumulated across process threads.

## Repeat commands and raw observations

```powershell
& "$root/d/tools/command_ux_render_profile.ps1" -Executable "$root/d-candidate.exe" `
    -OutputDirectory "$root/d-native-after-a" -MapDirectory $env:ECH_V3_ASSET_DIR
& "$root/d/tools/command_ux_render_profile.ps1" -Executable "$root/d-candidate.exe" `
    -OutputDirectory "$root/d-native-after-gpu" -MapDirectory $env:ECH_V3_ASSET_DIR `
    -Cases @('manual','dual') -RenderDiagnostics
& "$root/d/tools/command_ux_render_profile.ps1" -Executable "$root/d-candidate.exe" `
    -OutputDirectory "$root/d-native-after-b" -MapDirectory $env:ECH_V3_ASSET_DIR
& "$root/d/tools/command_ux_render_profile.ps1" -Executable "$root/d-baseline.exe" `
    -OutputDirectory "$root/d-native-before-c" -MapDirectory $env:ECH_V3_ASSET_DIR
python tools/analyse_command_ux_render_profile.py "$root/d-native-before-b" `
    "$root/d-native-after-a" "$root/d-native-after-b" "$root/d-native-before-c" `
    "$root/d-native-before-gpu" "$root/d-native-after-gpu"
```

The profile reports and raw frame/tick/renderer CSVs are in [the evidence directory](evidence/command-ux-performance-v1/render/). The [raw comparison archive](evidence/command-ux-performance-v1/render/native-captures.zip) retains all matching runs with metadata, per-frame timers and native battle timing rows. The [complete textual comparison](evidence/command-ux-performance-v1/render/paired-summary.txt) includes schedule, stage, tick, projection and pipeline observations for reproduction.
