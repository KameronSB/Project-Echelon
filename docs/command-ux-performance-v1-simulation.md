# Simulation performance, Command UX and Frontline Presentation V1

The headless release reference is `79647c94251e68bd1378289a88756d19967d5c9a`, the merge of Formation Movement V1.2. All production simulation code in the reference is unchanged. The reviewed march example adds optional per-tick digest collection and the congestion example and driver are supplied to both versions. Rust 1.98.0 (`88d9e12ae`), Windows x86-64, AMD Ryzen 9 5900X with 24 logical processors, identical lockfile and installed Northern Italy V3 data were used. Map SHA-256 is `3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c`.

The authoritative simulation remains in `ech_sim`. Performance measurements exclude Bevy and camera/input. The separate renderer measurements address frame delivery. Ordinary tick processing, formation-march admission, direct movement admission, and autonomous review execute with their normal validation and movement costs. No planner, combat, territorial or save rules were changed for these profiles.

## Workloads and method

- The installed map profiles run 17 cases, including Milan, Rejoin, Breakthrough, V3 containment/rejoin missions, one/three/five concurrent fronts, both national opponents under policies 2/3/4, and 1,025/5,125-unit synthetic worlds with concurrent fronts. The existing stage timer separates topology, Army, defence, offence, AI, movement and combat. One unmeasured reference run records canonical digest at each tick, then three timed repeats are reset from the identical initial world.
- The established reviewed formation movement profile uses 100/200 active Divisions (1,000/2,000 physical units). Larger worlds contain the same 200 active Divisions among 5,000/10,000/20,000 units. A 2,000-unit paired ridge choke case is also measured. Each run warms up once, then starts three timed repetitions from the same legal OOB, and verifies physical movement, capacity, arrival and replay from the tick-24 checkpoint. The added `--trace` option records every canonical authority digest in replay outside the timed interval.
- The new direct congestion profile starts every unit in a valid friendly cell. It admits one ordinary movement command for each physical unit, including real HQs, with four incoming members sharing each final cell. Both factions move in the same game. Every unit arrives within the 64-tick interval, and the 18 active ticks are reported separately. It covers 1,000/5,000/10,000/20,000 units simultaneously moving. A warmup/reference records every authoritative state and restores a checkpoint at tick 4. Three timed runs must have identical final authority, admitted route work and backlog. The 18 active-tick p95 and p99 are both that repeat's maximum because of nearest-rank quantiles.
- The existing command-intelligence examples measure ordinary Free Play, an Army attack and 1,000/5,000/10,000/20,000-unit legal OOBs with Manual and explicitly enabled Assisted command policies. They report per-phase tick delivery, diagnostic work and final canonical state.

Whole-process working/private set and sampled CPU time are read at a requested 20 ms interval. They include fixture setup, checkpoints, canonical encodings and evidence rather than just the tick interval. Short-lived peaks may occur between samples. Timed ticks exclude measurement output, canonical encoding and assertions. A separate standalone allocator-counted executable linked to each same release library counts allocations, zeroed allocations and reallocations plus requested bytes for the direct congestion admission and fixed-tick intervals. Its timing is excluded from the performance comparison. The wrapper is outside the workspace, and there is no unsafe code or new dependency in the product.

## Measured findings and changes

The initial five-front V3 peak was 10.080 ms, with topology p95 3.412 ms and peak 5.864 ms. Its high-cost ticks included up to 1,740 legal candidate paths. Degree-two physical boundary graphs previously walked the same prefix afresh for each start/end pair, building a visited set and duplicate path key each time. The solver now walks once per start and direction up to all reachable candidate endpoints, then scores every same candidate using the existing exact symmetric integer metric and stable directed-edge tie break. The distance table reuses one reverse-distance buffer and shares the identical authored/seed result when the distance tables are equal. A differential test checks every independent start/end walk across both an open boundary and a disconnected closed pocket.

The initial full 20,000-unit congestion produced 20,000 route searches visiting 222,905 nodes and 18 active ticks. The 64-tick median is mostly the idle portion, 0.4 microseconds. The first measurement window's active median is 6.425 ms and active p95 is 68.021 ms (highest observed 69.780 ms). The separate allocator-counted run recorded 241,438 allocation/reallocation calls and 28,506,901 requested bytes during the 64 ticks. `ContactIndex` created heap buffers for six already fixed-size neighbours on each entry; occupancy entry also cloned both coordinate vectors before committing. Contact neighbours now use the original checked array directly. Occupancy retains all prior validation, mutates the two distinct stacks in place and reuses an emptied single-unit buffer for a vacant destination.

Reviewing long march progress also identified a participant-vector clone per held plan per tick and repeated collection of its lease owners, including completed holds. The derived sorted active ID cache is invalidated whenever a lease owner is inserted or removed and reset on restore. The admitted participant buffer is reused while every held status still evaluates unit eligibility, contact, coordinate/control and order state. Equality and serialization omit this disposable cache. Warm-cache release/cancel tests check the last lease and retained cancelled status.

The Bevy audit found full unit-duty reads on every counter for reserve badges. `unit_reserve_status` now invokes the same retained role and commitment logic, with early returns for ordinary non-reserves and without allocating reasons or querying HQ diagnostics. Full inspector detail retains its existing interface and meaning. The focused test compares compact and detailed reserve facts and confirms passive reads leave authority and work counters unchanged.

## Reproduction

Use isolated reference and candidate checkouts, with the same measurement examples/scripts copied to the reference prior to compilation. Preserve the release executables between builds, and stop other builds and interactive tasks during timing windows.

```powershell
$env:RUSTUP_TOOLCHAIN='1.98.0'
$env:CARGO_NET_OFFLINE='true'
$assets='E:/Project-Echelon/map-generation/output/northern-italy-v3'
cargo build --offline --locked --release -p ech_sim --example formation_movement_benchmark --example intelligence_baseline --example intelligence_benchmark --example v3_playable_benchmark --example command_ux_sim_congestion --target-dir $build
cargo test --offline --locked --release -p ech_sim --lib --no-run --target-dir $build
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -StageExecutable $testExe -OutputDirectory $result -MapDirectory $assets -RunSet all
```

The [reference](evidence/command-ux-performance-v1/sim/alloc-reference.json) and [candidate](evidence/command-ux-performance-v1/sim/alloc-candidate.json) counting runs include all 64 authority samples. The allocator wrapper stayed outside the workspace, whose crates forbid unsafe code. Its source and binaries are local scratch artifacts. Rebuilding them elsewhere requires an equivalent counting wrapper. The checked-in safe example and analyzer reproduce the ordinary workload and verify the trace independently. The following is the link command with the local dependency filenames, run separately against each revision's matching rlibs before saving the worker binary.

```powershell
$lib = "$profileRoot/c-build/release"
rustc --edition 2024 -C opt-level=3 "$profileRoot/c-counting-congestion.rs" -L "dependency=$lib/deps" -L "native=$lib/build/blake3-c976ecac2e303ab0/out" --extern "ech_sim=$lib/deps/libech_sim-19f003157403c68e.rlib" --extern "ech_core=$lib/deps/libech_core-7f58ccd0d46c1413.rlib" --extern "serde_json=$lib/deps/libserde_json-25158f8f1c891b49.rlib" -o "$examples/counting-congestion.exe"
```

For the actual runs, the reference executables and both builds were retained under `$env:TEMP/ech-cux1-79647c9`. The output from each invocation is in that directory, with `c-before-a` holding the initial full reference window. Each profile CSV provides the per-tick timing/work/backlog columns. Compare every common `*.digests`, direct-congestion `authority_trace` and reviewed-march `restart.authority_trace` value byte for byte. Integer route work, arrival, backlog and active status must also agree. The separate intelligence examples retain their final authority digests per repeat.



## First paired measurements

The reference ran first and the candidate ran second, both in coordinated quiet measurement windows. All 7,835 per-tick authoritative digests are identical, as are the common per-tick work and backlog columns, reviewed departure/arrival outcomes, route counts and final authority digests from 12 command-intelligence workloads. Full summary evidence includes per-case work, process CPU/memory and trace SHA-256 values. [First pair data](evidence/command-ux-performance-v1/sim/comparison-a.json).

Each timing cell is median / p95 / p99 / maximum milliseconds. Front profiles use all timed ticks across three repeats. March and congestion profiles use the median of the three repeat quantiles and the largest observed maximum.

| Real or synthetic active front | Reference | Candidate | Topology p95, reference to candidate |
| --- | ---: | ---: | ---: |
| Fronts-1 | 0.007/1.051/1.793/3.485 | 0.007/0.996/1.769/2.834 | 0.000 to 0.000 |
| Fronts-3 | 0.386/4.416/6.340/7.555 | 0.382/3.932/5.397/7.386 | 1.317 to 0.912 |
| Fronts-5 | 1.139/6.421/8.529/10.080 | 1.107/5.108/6.326/8.139 | 3.412 to 1.810 |
| Milan | 1.363/5.024/7.402/10.017 | 1.395/4.270/6.191/9.511 | 2.715 to 1.623 |
| Rejoin | 1.931/6.237/11.270/18.001 | 1.889/4.984/8.683/10.624 | 3.222 to 1.526 |
| Breakthrough | 0.029/0.505/1.592/1.977 | 0.023/0.538/1.126/2.099 | 0.000 to 0.000 |
| V3-Dual | 1.918/5.192/8.062/9.165 | 1.889/4.533/7.268/10.032 | 2.635 to 1.646 |
| V3-Reduce | 1.420/6.023/8.242/9.941 | 1.401/4.734/6.681/10.148 | 2.985 to 1.662 |
| V3-Rejoin | 2.014/6.470/11.492/16.030 | 1.942/5.049/8.518/10.117 | 3.164 to 1.530 |
| AI-A | 1.145/3.086/4.927/6.917 | 1.112/2.743/3.909/4.992 | 0.000 to 0.000 |
| AI-B | 0.950/3.016/4.176/4.622 | 0.961/2.646/3.328/4.132 | 0.000 to 0.000 |
| V3-AI-A | 0.864/2.736/3.937/5.510 | 0.874/2.528/3.491/4.149 | 0.000 to 0.000 |
| V3-AI-B | 0.557/2.708/4.384/5.762 | 0.563/2.296/3.171/5.003 | 0.000 to 0.000 |
| V31-AI-A | 0.257/2.675/3.918/5.218 | 0.254/2.112/3.668/4.052 | 0.000 to 0.000 |
| V31-AI-B | 0.088/1.892/3.829/6.452 | 0.097/1.912/3.136/5.951 | 0.000 to 0.000 |
| Synthetic-1025-5 | 0.109/1.857/6.953/10.359 | 0.115/1.863/4.697/10.484 | 0.000 to 0.000 |
| Synthetic-5125-12 | 0.304/4.968/17.615/57.420 | 0.323/4.985/11.943/56.467 | 0.000 to 0.000 |

The strongest installed-map p95 gains occur in five fronts (20.5%), Rejoin (20.1%) and V3 pocket reduction (21.4%). Topology p95 falls 47.0% for five fronts and 52.6% for Rejoin. AI B policy 4 p95 rises 1.0%, while its p99 falls 18.1%; several individual maxima increase. The 5,125-unit active-front p95 is flat, and its p99 decreases 32.2%. Its largest ticks still spend substantial work accepting initial movement/frontage orders.

| Fully active congestion | Reference active ticks | Candidate active ticks | Peak working set MiB, reference to candidate |
| ---: | ---: | ---: | ---: |
| 1000 | 0.204/2.484/2.484/2.496 | 0.197/2.244/2.244/2.247 | 11.06 to 11.14 |
| 5000 | 1.322/16.236/16.236/17.381 | 1.138/13.304/13.304/15.355 | 29.43 to 29.42 |
| 10000 | 2.697/36.081/36.081/36.754 | 2.216/27.552/27.552/28.000 | 53.48 to 53.51 |
| 20000 | 6.425/68.021/68.021/69.780 | 6.377/61.594/61.594/73.415 | 100.08 to 100.10 |

20,000 simultaneously active units have a p95 of 61.594 ms after the change, 9.4% below the original, but highest observed maximum rises 5.2%. The whole 64-tick window contains 46 idle ticks; the detailed JSON retains both active and all-tick quantiles. Whole-worker sampled CPU at 20,000 units decreases from 8437.5 to 7953.1 ms. Peak working set remains essentially flat (100.08 to 100.10 MiB).

| Reviewed formation-march case | Reference active ticks | Candidate active ticks |
| --- | ---: | ---: |
| march-1000 | 0.505/2.418/2.541/2.676 | 0.497/2.207/2.319/2.403 |
| march-5000 | 1.109/5.469/6.048/8.415 | 1.052/4.859/5.015/7.743 |
| march-10000 | 1.069/5.329/5.620/13.842 | 1.057/5.043/5.193/13.005 |
| march-20000 | 1.078/5.456/6.057/24.126 | 1.049/5.119/5.582/26.701 |
| choke-2000 | 1.625/4.206/5.358/9.082 | 1.376/3.848/4.850/6.088 |

The 20,000-unit reviewed movement case has 2,000 actual marching members, with every uncommanded member stationary throughout replay. Its p95 decreases 6.2%, while the maximum rises 10.7%. No route work, arrival coordinate, held ownership, or release tick changes. The 2,000-unit shared choke also preserves all physical arrivals and the release tick.

| Allocation measurement, 20,000 direct movement units | Reference | Candidate |
| --- | ---: | ---: |
| Admission allocation/reallocation calls | 347,904 | 347,904 |
| Admission requested bytes | 51,506,048 | 51,506,048 |
| Fixed-tick allocation/reallocation calls | 241,438 | 96,588 |
| Fixed-tick requested bytes | 28,506,901 | 24,637,501 |

Fixed ticks make 60.0% fewer allocation/reallocation calls and request 13.6% fewer bytes. These are real instrumented allocator requests, including reallocations at their requested new size. Requested bytes sum allocation traffic, independent of peak live or resident memory. Process-level working-set samples are separate.

Manual Free Play settled median/p95 is 0.4/18.4 microseconds before and 0.4/17.7 microseconds after. The 20,000-unit quiet Assisted workload settles at 19.2/20.4 microseconds before and 23.5/24.7 microseconds after in this first window. Its authority and work counts are identical. The reverse-order measurements below narrow the difference. The full JSON exposes all normal-game and scale phases.

Remaining hotspots include offensive and defensive reconsideration, exact route admission and command summary reduction. The 20,000-unit direct case performs 174,000 Battalion summary evaluations over 18 active ticks; the final active tail remains too large for a universal sub-frame claim. The previous macro-corridor experiment already changed valid routes or saved little work, so exact micro routing is retained. Observed overall gains are smaller than 10x.

### Exact profile invocation

The paired runs used the saved executable directories `c-baseline` and `c-candidate`, each created from the shared measurement code. They remain with the raw files under the temporary root. For each version, set `$examples` and `$result` as shown, then issue the commands sequentially. The reverse window uses the candidate first and the reference second.

```powershell
$profileRoot = Join-Path $env:TEMP 'ech-cux1-79647c9'
$assets = 'E:/Project-Echelon/map-generation/output/northern-italy-v3'
$examples = "$profileRoot/c-baseline"
$result = "$profileRoot/c-before-a"
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory $result -MapDirectory $assets -RunSet congestion
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$result/march" -MapDirectory $assets -RunSet march
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$result/active" -MapDirectory $assets -StageExecutable "$examples/stages.exe" -RunSet fronts
& ./tools/command_ux_sim_profile.ps1 -ExampleDirectory $examples -OutputDirectory "$result/intel" -MapDirectory $assets -RunSet intelligence
& "$examples/counting-congestion.exe" 20000 "$result/alloc-20000.json" 1
```

The allocation worker source is the temporary file `c-counting-congestion.rs` (SHA-256 `8b181f9b43a7f2fdc4520318af2391bcc74e7d3755899152aeb2a941e4b0137f`), copied from the safe congestion example and instrumented only at allocator entry points, before admission and around each tick. It links the same release `ech_sim`, `ech_core` and `serde_json` rlibs with `rustc --edition 2024 -C opt-level=3`, the release dependency directory and the existing native BLAKE3 library path. One timed trial is used for counting only. The raw allocator file remains under the same temporary root. The checked-in analyzer reproduces the authority and work comparisons without running another simulation.

```powershell
python tools/command_ux_sim_compare.py "$profileRoot/c-before-a" "$profileRoot/c-after-a" "$profileRoot/c-compare-a-verified.json"
```

The candidate release library test executable ran with `--test-threads=4` and 949 tests passed, zero failed and 16 opt-in tests ignored. The five release stage workers completed successfully in both reference and candidate runs. The integrated project's full workspace verification is reported in the lead acceptance evidence.


## Reverse-order confirmation

The complete candidate profile ran first, then the complete reference profile, producing an ABBA pair order across the two coordinated windows. Each timed profile used three resets/repeats. The second analyzer run again matched 7,835 authoritative states, all common work/backlog columns and final intelligence digests. All trace hashes and recorded work in the two independent pairs are identical. [Reverse pair data](evidence/command-ux-performance-v1/sim/comparison-b.json).

| Case | First pair p95 (ms), reference to candidate | Reverse pair p95 (ms), reference to candidate | Reverse p99 (ms), reference to candidate |
| --- | ---: | ---: | ---: |
| Fronts-1 | 1.051 to 0.996 | 0.978 to 0.877 | 1.782 to 1.787 |
| Fronts-3 | 4.416 to 3.932 | 4.682 to 3.886 | 6.935 to 4.766 |
| Fronts-5 | 6.421 to 5.108 | 6.399 to 5.209 | 8.732 to 6.314 |
| Milan | 5.024 to 4.270 | 5.511 to 5.460 | 7.955 to 7.699 |
| Rejoin | 6.237 to 4.984 | 6.066 to 5.350 | 11.806 to 8.914 |
| V3-Dual | 5.192 to 4.533 | 5.388 to 4.662 | 8.374 to 6.850 |
| V3-Reduce | 6.023 to 4.734 | 6.164 to 4.755 | 8.290 to 6.682 |
| V3-Rejoin | 6.470 to 5.049 | 6.204 to 5.073 | 11.623 to 8.175 |
| V31-AI-A | 2.675 to 2.112 | 2.671 to 2.048 | 4.365 to 3.229 |
| V31-AI-B | 1.892 to 1.912 | 1.918 to 1.871 | 4.375 to 3.329 |
| Synthetic-1025-5 | 1.857 to 1.863 | 1.909 to 1.891 | 7.103 to 4.848 |
| Synthetic-5125-12 | 4.968 to 4.985 | 5.513 to 5.004 | 20.046 to 12.134 |
| congestion-1000 | 2.484 to 2.244 | 2.729 to 2.270 | 2.729 to 2.270 |
| congestion-5000 | 16.236 to 13.304 | 16.189 to 13.138 | 16.189 to 13.138 |
| congestion-10000 | 36.081 to 27.552 | 33.255 to 29.361 | 33.255 to 29.361 |
| congestion-20000 | 68.021 to 61.594 | 68.449 to 61.777 | 68.449 to 61.777 |
| march-1000 | 2.418 to 2.207 | 2.395 to 2.212 | 2.524 to 2.307 |
| march-5000 | 5.469 to 4.859 | 5.387 to 4.950 | 6.442 to 5.176 |
| march-10000 | 5.329 to 5.043 | 5.513 to 4.969 | 6.026 to 5.412 |
| march-20000 | 5.456 to 5.119 | 5.636 to 5.233 | 5.888 to 6.002 |
| choke-2000 | 4.206 to 3.848 | 4.240 to 4.031 | 5.650 to 5.198 |

Five concurrent fronts keep a consistent p95 decrease of 18.6% to 20.5%. The topology stage p95 falls from 3.319 to 1.878 ms in the reverse pair (43.4%), and from 3.412 to 1.810 ms in the first pair (47.0%). Pocket reduction p95 improves in both windows. The largest 5,125-unit combat fixture p99 drops from 20.046 to 12.135 ms (39.5%) in reverse. Its initial-work maximum remains 61.073 ms. Rejoin and Milan median tick times worsen in the reverse pair even while topology tails improve, so the median benefit varies by game.

All four fully active congestion scales have lower p95 in both pairs; the 20,000-unit p95 reduction is about 9-10%. Its reverse active median decreases from 5.908 to 5.247 ms and maximum from 73.714 to 68.706 ms. The reviewed 20,000-unit mixed march has persistent increases in maximum from 24.126 to 26.701 ms and 25.044 to 28.672 ms. Tail p95 decreases in both pairs, and the reverse p99 increases slightly. This initial/isolated worst-case work remains a limitation.

The ordinary 78-unit Manual Free Play settled p95 decreases from 28.4 to 17.5 microseconds in reverse. The 20,000-unit Assisted settled p95 increases from 25.1 to 25.9 microseconds (0.8 microseconds) and its median falls from 21.9 to 20.2 microseconds. The first-pair Assisted p95 increase is 4.3 microseconds; deterministic work is identical. Both observed differences are disclosed. Current data supports repeatable improvements in active frontage and congestion tails, with remaining worst-case and quiet-controller variability.

The reverse pair repeated the four profile invocations with the candidate executable directory `c-candidate` and output `c-after-b`, followed by `c-baseline` and output `c-before-b`. Allocations were counted only in the independent first-pair observation. The reverse analyzer ran as follows.

```powershell
python tools/command_ux_sim_compare.py "$profileRoot/c-before-b" "$profileRoot/c-after-b" "$profileRoot/c-compare-b.json"
```
