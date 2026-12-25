# Project Echelon · Combat Support V2 simulation measurements

[Worker reports, exact counts and executable fingerprints](headless.json) · [Prior artillery measurements](../artillery-fire-support-v1/headless.md)

## What changed in movement

At 20,000 units the artillery control executed **zero route searches during all 280 ticks**. It had already visited 5,724,503 nodes in 23,000 admission searches for the mixed move. Mass transport visited 706,000 nodes in 5,000 searches. This separated route admission from the execution work on each active tick. The mass transport worker recorded 1,169,611 leaf summary visits and 818,405 heap requests during execution.

- Movement now leaves the two shared contact neighbours alone. Ordinary adjacent entries update eight counters instead of twelve. The index retains its existing fallback at integer boundaries. Tests compare movement in both directions, on negative coordinates and near the integer limits, against removal followed by placement.
- Occupancy checks accumulate friendly stack cost and identify a hostile blocker in one pass. Entry still validates the origin, terrain, control and destination before applying any change.
- Transport reads the next cell from the current order. It still checks control and hostile occupants on every active tick. A pure loading or reassembly countdown publishes the changed unit through the same path as an in-flight countdown. Initial organisation loss, phase transitions, reserve notifications and independent changes keep the full refresh.
- Dirty command summaries reduce in depth batches. Each level retains ascending stable ID order and collapses duplicate parents before visiting them. A single map entry lookup compares and publishes the summary. No cohort, route, position or deadline is deferred.

The isolated movement revision saved **54,000** leaf reductions on mass transport and **27,000** on mixed moves. It cut tick allocation calls by **21.0%** and **17.0%**, respectively. Admission allocation calls and requested bytes stayed identical. Both movement controls match their archived final authority digests, route counts, child reductions, outcomes and artillery work. A membership transaction can still rebuild the graph and all leaf summaries. The staggered loan fixture exposes this cost.

## Matched 20,000-unit controls

The baseline is the retained Artillery V1 executable, verified by SHA-256 against [the delivery record](../artillery-fire-support-v1/observations.json). The movement revision is `9a73271` in the isolated checkout, based on `85acfa1` plus the new type definitions in `ebf63e0`. The integrated branch carries the movement patch as `00ebbd4`. The integrated simulation and example match `d10682f`. The V19 replay test landed in `e713af9`. All control workers use `--artillery` and contain zero V2 specialists. The integrated rows for combat and loans use the same workloads as the archived controls.

Each worker runs a physical reference then two timed repetitions. Active ticks begin with outstanding movement, a live fight or a loan. The tables show the higher latency of the two repetitions per statistic and the lower active throughput. Percentiles use nearest rank with an interpolated median. For 44 active loan ticks the active p99 is the maximum. Working set covers the whole process, including setup, reference, clones and final validation. Allocation traffic covers only calls during the specified intervals in a separately instrumented process. The controls below use allocation counts from a local build of the baseline source (`85acfa1`) and the isolated movement build.

| Case | Revision | Active / delivered | Active p50 / p95 / p99 / max, ms | All p50 / p95 / p99 / max, ms | Active ticks/s | Peak MiB | Tick calls / requested MiB | Leaf visits |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| Mixed | baseline | 209/280 | 12.8855 / 41.8734 / 54.3731 / 79.1212 | 8.6272 / 37.5766 / 54.3731 / 79.1212 | 64.0 | 306.7 | 625,350 / 161.23 | 716,889 |
| Mixed | movement | 209/280 | 13.4084 / 43.3609 / 51.8535 / 71.6829 | 8.9614 / 39.1452 / 51.8535 / 71.6829 | 60.4 | 309.3 | 519,131 / 133.82 | 689,889 |
| Mixed | integrated | 209/280 | 10.1541 / 35.8701 / 45.3236 / 53.2942 | 6.2847 / 33.8261 / 45.3236 / 53.2942 | 77.4 | 309.0 | – | 689,889 |
| Mass | baseline | 144/280 | 35.9453 / 71.0942 / 95.9085 / 97.8644 | 17.0939 / 61.9926 / 93.9470 / 97.8644 | 27.1 | 310.4 | 818,405 / 192.98 | 1,169,611 |
| Mass | movement | 144/280 | 29.5323 / 60.6515 / 74.1648 / 77.9053 | 13.7880 / 51.4664 / 71.9731 / 77.9053 | 32.0 | 312.5 | 646,258 / 146.88 | 1,115,611 |
| Mass | integrated | 144/280 | 24.4639 / 53.6737 / 70.1348 / 70.7597 | 11.3306 / 44.6850 / 63.1059 / 70.7597 | 38.4 | 313.1 | – | 1,115,611 |
| Combat | integrated | 80/280 | 0.0330 / 18.7331 / 30.5526 / 30.5526 | 0.0009 / 9.7768 / 20.4522 / 30.5526 | 282.2 | 98.8 | – | 158,672 |
| Loans | integrated | 44/280 | 0.0005 / 36.7010 / 40.0146 / 40.0146 | 0.0003 / 0.0052 / 36.7010 / 40.0146 | 150.7 | 135.1 | – | 144,000 |

The higher of the two mass transport p99 values fell from 95.91 to 74.16 ms with the movement patch and measured 70.13 ms after integration. Mixed movement measured 54.37, 51.85 and 45.32 ms in the same order. The isolated mixed median and p95 rose, and throughput dropped from 64.0 to 60.4 active ticks per second while a native run shared the machine. Integrated controls matched all four archived final digests. Synchronized edges still produce long ticks. At 20,000 units the V2 mass run needs more than 60 ms at p99, which can exceed a renderer frame budget if run synchronously.

## Mixed support workload

Every Division contains one HQ and nine Battalions. Four are manoeuvre units, two are artillery, one is anti-tank, one is anti-air and one is a combat engineer. The fixture rotates both specialist weights, all four artillery classes and the six earlier manoeuvre types. Timing excludes fixture setup and validation.

- **Mixed** alternates successive country pairs between ordinary 12-row marches and 25-row transport, using the same targets and order limits as the artillery fixture. The ordinary target stays within the existing 192-tick admission horizon for heavy units.
- **Mass** admits every unit to transport. The worker checks actual positions, completion, manual holds and an empty movement backlog.
- **Combat** alternates the attacking country. An armoured unit attacks infantry with an adjacent anti-tank Battalion and engineer. One artillery unit per Division is held under a country command. The other may support combat from finite inventory. Every worker requires actual AT, engineering and artillery duties. AA remains passive. Specialists stay outside the direct engagement and retain their equipment. This fixture uses no supply deliveries.
- **Loans** creates eight staggered, temporary battle groups. Each borrows one AT, AA and engineering Battalion, checks the host recipient and requires restoration of each original recipient at expiry. The number of loans stays fixed as the rest of the roster grows.

| Case | Units | Active / delivered | Active p50 / p95 / p99 / max, ms | All p50 / p95 / p99 / max, ms | Active ticks/s | Peak MiB |
|---|---:|---:|---:|---:|---:|---:|
| Mixed | 1,000 | 209/280 | 0.2670 / 1.1638 / 1.5599 / 2.3835 | 0.1880 / 1.0818 / 1.5599 / 2.3835 | 2,451.2 | 22.2 |
| Mixed | 5,000 | 209/280 | 1.7280 / 7.0975 / 8.8859 / 12.2340 | 1.0950 / 6.3110 / 8.8859 / 12.2340 | 404.7 | 83.7 |
| Mixed | 10,000 | 209/280 | 6.1244 / 21.2894 / 29.3212 / 32.6546 | 4.1411 / 18.3830 / 29.3212 / 32.6546 | 128.6 | 160.4 |
| Mixed | 20,000 | 209/280 | 14.4097 / 41.6116 / 54.4866 / 106.0723 | 8.6906 / 39.3691 / 54.4866 / 106.0723 | 61.6 | 311.5 |
| Mass | 1,000 | 144/280 | 0.7596 / 1.8113 / 2.6133 / 2.6544 | 0.3234 / 1.5959 / 2.4634 / 2.6544 | 1,136.1 | 21.8 |
| Mass | 5,000 | 144/280 | 8.0344 / 16.2225 / 19.4472 / 19.8398 | 3.0383 / 13.2906 / 18.4073 / 19.8398 | 124.5 | 83.8 |
| Mass | 10,000 | 144/280 | 12.3689 / 25.4874 / 34.1130 / 34.2342 | 5.8530 / 22.1477 / 30.5567 / 34.2342 | 75.5 | 161.9 |
| Mass | 20,000 | 144/280 | 24.6947 / 54.0572 / 68.0656 / 68.3655 | 11.6383 / 46.0736 / 67.0991 / 68.3655 | 37.3 | 314.9 |
| Combat | 1,000 | 128/280 | 0.0192 / 0.6522 / 0.7238 / 1.2067 | 0.0017 / 0.5645 / 0.7232 / 1.2067 | 6,138.4 | 11.3 |
| Combat | 5,000 | 128/280 | 0.1426 / 3.9581 / 4.5126 / 6.4738 | 0.0073 / 3.4663 / 4.3417 / 6.4738 | 1,020.9 | 30.3 |
| Combat | 10,000 | 128/280 | 0.3462 / 10.0243 / 13.3671 / 14.2661 | 0.0196 / 8.5286 / 10.5741 / 14.2661 | 412.6 | 53.7 |
| Combat | 20,000 | 128/280 | 0.8210 / 21.5748 / 31.9609 / 48.4167 | 0.0410 / 18.4974 / 22.6645 / 48.4167 | 181.4 | 100.5 |
| Loans | 1,000 | 44/280 | 0.0004 / 1.3326 / 1.4311 / 1.4311 | 0.0003 / 0.0008 / 1.3326 / 1.4311 | 4,235.8 | 12.7 |
| Loans | 5,000 | 44/280 | 0.0004 / 7.5303 / 8.2024 / 8.2024 | 0.0003 / 0.0016 / 7.5303 / 8.2024 | 747.8 | 40.0 |
| Loans | 10,000 | 44/280 | 0.0008 / 17.3507 / 18.1918 / 18.1918 | 0.0003 / 0.0033 / 17.3507 / 18.1918 | 323.8 | 72.8 |
| Loans | 20,000 | 44/280 | 0.0005 / 38.0669 / 40.0980 / 40.0980 | 0.0006 / 0.0074 / 38.0669 / 40.0980 | 147.4 | 138.2 |

At 20,000 units the mixed V2 p99 was 54.49 ms, 9.16 ms above its integrated artillery control. The slowest V2 mixed tick was 106.07 ms and the slowest control was 53.29 ms. The workloads have different movement profiles and admission searches visited 352,873 fewer nodes in V2. Background compilation overlapped the V2 run, so these samples cannot isolate the cost of support. Mass transport p99 was 2.07 ms below its integrated artillery control. The combat workload remained active for 128 ticks compared with 80 in the control.

Route work is admission searches / visited nodes. All timed executions consumed zero additional route searches. Summary work counts leaf / child visits. Duty counts record actual AT / engineer / artillery uses. The allocation companion checks the same final digest, outcomes and support records in a separate process. Each table entry sums the 280 tick intervals, including quiet ticks. The linked JSON also retains admission allocation totals, per-tick allocation maxima and admission latencies.

| Case | Units | Outcome | Routes | Summary work | Duties | Tick calls / requested MiB | Digest prefix |
|---|---:|---|---:|---:|---:|---:|---|
| Mixed | 1,000 | 1,000 arrived | 1,150 / 268,909 | 34,558 / 36,249 | 0 / 0 / 0 | 31,689 / 5.75 | 4cb35c54d28a |
| Mixed | 5,000 | 5,000 arrived | 5,750 / 1,343,339 | 173,448 / 182,391 | 0 / 0 / 0 | 136,960 / 33.58 | eed773a11f59 |
| Mixed | 10,000 | 10,000 arrived | 11,500 / 2,685,944 | 347,055 / 365,019 | 0 / 0 / 0 | 264,314 / 66.72 | ca7d28e794a5 |
| Mixed | 20,000 | 20,000 arrived | 23,000 / 5,371,630 | 694,315 / 730,407 | 0 / 0 / 0 | 521,030 / 133.91 | 13ffcafae8e4 |
| Mass | 1,000 | 1,000 arrived | 250 / 35,300 | 55,461 / 53,613 | 0 / 0 / 0 | 36,939 / 6.21 | badc77f2073c |
| Mass | 5,000 | 5,000 arrived | 1,250 / 176,500 | 278,643 / 271,155 | 0 / 0 / 0 | 166,661 / 36.60 | 8b0d1300e74e |
| Mass | 10,000 | 10,000 arrived | 2,500 / 353,000 | 557,609 / 543,054 | 0 / 0 / 0 | 327,013 / 73.34 | 9124f76a9152 |
| Mass | 20,000 | 20,000 arrived | 5,000 / 706,000 | 1,115,627 / 1,086,936 | 0 / 0 / 0 | 647,473 / 147.11 | 230a448bc089 |
| Combat | 1,000 | 50 battles | 0 / 0 | 13,984 / 5,250 | 1,537 / 1,537 / 556 | 24,820 / 1.79 | 5b065d257884 |
| Combat | 5,000 | 250 battles | 0 / 0 | 69,784 / 26,250 | 7,687 / 7,687 / 2,756 | 116,252 / 8.52 | b157784eb4fd |
| Combat | 10,000 | 500 battles | 0 / 0 | 139,500 / 52,500 | 15,375 / 15,375 / 5,500 | 230,207 / 17.04 | b8b9645e4a3c |
| Combat | 20,000 | 1,000 battles | 0 / 0 | 279,000 / 105,000 | 30,750 / 30,750 / 11,000 | 457,580 / 34.05 | db33145bad56 |
| Loans | 1,000 | 24 returns | 0 / 0 | 7,200 / 9,600 | 0 / 0 / 0 | 33,632 / 6.73 | 459229e2a1a0 |
| Loans | 5,000 | 24 returns | 0 / 0 | 36,000 / 48,000 | 0 / 0 / 0 | 164,192 / 33.37 | 4c6870747e50 |
| Loans | 10,000 | 24 returns | 0 / 0 | 72,000 / 96,000 | 0 / 0 / 0 | 327,256 / 66.77 | d32be914401a |
| Loans | 20,000 | 24 returns | 0 / 0 | 144,000 / 192,000 | 0 / 0 / 0 | 653,328 / 133.50 | 71228c8a690f |

## Replay and limits

The V19 replay test uses the installed Northern Italy V3 package. The parent saves the live Reload opening at tick 164 and passes only save bytes to a fresh process. That process rebuilds the supplied map environment, checks byte-identical re-encoding and separately inspects every specialist each tick. Both runs require another supported exchange with U1081, valid movement, combat and destination indexes, and identical canonical digests at all 49 samples through tick 212.

These scale runs preceded the final cooldown and transport ETA fixes. The synthetic movement fixtures have no river crossings. A separate regression test with a ready engineer at a river exposed a 14-tick transport quote for a 20-tick journey. Transport admission now charges the full river cost. Both countries must see the same 20-tick quote, countdown and arrival, with no engineering duty consumed.

Measurements used Windows x86-64 and Rust 1.98.0. An earlier game remained open. A native benchmark overlapped the isolated movement measurements. Three-second process samples showed a Rust compiler during part of the integrated mixed V2 series, including the 20,000-unit case. No compiler appeared during the subsequent timed V2 series or the integrated artillery controls. Treat timing as descriptive. Reproducing authority, counts and physical outcomes is the portable check. These headless workers advance the simulation as fast as possible. Frame rate, zoom, discarded time and backlog require the separate native capture.

## Reproduction

Run the commands from a clean checkout for the indicated revision. The example, tests and scripts are independent of product UI telemetry. The original workers used a dedicated Cargo directory and separate output directories in each checkout.

```powershell
$env:ECH_V3_ASSET_DIR='E:/Project-Echelon/map-generation/output/northern-italy-v3'
$build='E:/Project-Echelon/target/csv2/dbuild'
cargo +1.98.0 build --offline --locked --target-dir $build -j4 --release -p ech_sim --example formation_movement_benchmark
$worker="$build/release/examples/formation_movement_benchmark.exe"
# Run once per build. The baseline used the archived candidate-move.exe.
foreach ($case in 'mass','mixed') {
    & ./tools/formation_movement_profile.ps1 -Executable $worker -OutputDirectory ./target/comparison -Divisions @(2000) -Strategic $case -Artillery -Repeats 2 -Ticks 280
}
# Integrated build
foreach ($case in 'mixed','mass','combat','loans') {
    & ./tools/formation_movement_profile.ps1 -Executable $worker -OutputDirectory ./target/matrix -Divisions @(100,500,1000,2000) -Strategic $case -Support -Repeats 2 -Ticks 280
}
foreach ($case in 'mixed','mass','combat','loans') {
    & ./tools/formation_movement_profile.ps1 -Executable $worker -OutputDirectory ./target/control -Divisions @(2000) -Strategic $case -Artillery -Repeats 2 -Ticks 280
}
cargo +1.98.0 test --offline --locked --target-dir $build -j4 -p ech_sim --lib -- contact::tests state::redeployment::tests --test-threads=2
cargo +1.98.0 test --offline --locked --target-dir $build -j4 -p ech_sim --test combat_support_replay -- --ignored --nocapture
cargo +1.98.0 fmt --all -- --check
cargo +1.98.0 clippy --offline --locked --target-dir $build -j4 -p ech_sim --lib --example formation_movement_benchmark --test combat_support_replay -- -D warnings
# Transport quote regression and verification after the correction
cargo +1.98.0 test --offline --locked --target-dir $build -j4 -p ech_sim --lib transport_eta_and_execution -- --nocapture
cargo +1.98.0 test --offline --locked --target-dir $build -j4 -p ech_sim --lib -- state::engineering::tests state::redeployment::tests contact::tests --test-threads=2
cargo +1.98.0 clippy --offline --locked --target-dir $build -j4 -p ech_sim --lib --tests --example formation_movement_benchmark -- -D warnings
```

<details>
<summary>Standalone allocation measurement</summary>

Use a fresh build directory containing one release library for each dependency. The helper below is a local measurement recipe. It copies the example under the ignored target directory, links the same release libraries and forwards allocation, zeroed allocation, deallocation and reallocation to Rust's system allocator. A reallocation counts as one request for the new size. Summed requested bytes measure traffic, independent of resident memory. Timing from this wrapper is discarded. The workspace forbids unsafe product code and gains no dependency or allocator change.

Save this block as `target/alloc.py`.

```python
from pathlib import Path
import sys, subprocess
build=Path(sys.argv[1]).resolve()/"release"
root=Path("target")/sys.argv[2]
root.mkdir(exist_ok=True,parents=True)
src=Path('crates/ech_sim/examples')
(root/'support').mkdir(exist_ok=True)
for path in [src/'formation_movement_benchmark.rs',*sorted((src/'support').glob('*.rs'))]:
    data=path.read_text()
    if path.name=='formation_movement_benchmark.rs':
        data+="""
mod allocations {
    use std::alloc::{GlobalAlloc,Layout,System};
    use std::sync::atomic::{AtomicU64,Ordering::Relaxed};
    pub struct Count;
    #[global_allocator]
    static ALLOC:Count=Count;
    static N: AtomicU64=AtomicU64::new(0);
    static B: AtomicU64=AtomicU64::new(0);
    pub fn read()->(u64,u64){(N.load(Relaxed),B.load(Relaxed))}
    pub fn diff(base:(u64,u64))->(u64,u64){let (n,b)=read();(n-base.0,b-base.1)}
    fn record(size:usize){N.fetch_add(1,Relaxed);B.fetch_add(size as u64,Relaxed);}
    // The counting wrapper does not change the system allocator's pointers or layouts.
    unsafe impl GlobalAlloc for Count {
        unsafe fn alloc(&self,l:Layout)->*mut u8{record(l.size());unsafe{System.alloc(l)}}
        unsafe fn alloc_zeroed(&self,l:Layout)->*mut u8{record(l.size());unsafe{System.alloc_zeroed(l)}}
        unsafe fn dealloc(&self,p:*mut u8,l:Layout){unsafe{System.dealloc(p,l)}}
        unsafe fn realloc(&self,p:*mut u8,l:Layout,s:usize)->*mut u8{record(s);unsafe{System.realloc(p,l,s)}}
    }
}
"""
    if path.name in ['battalion_roles.rs','strategic_redeployment.rs']:
        data=data.replace('let mut admission = Vec::new();','let mut alloc_admit = (0u64,0u64); let mut alloc_ticks = Vec::with_capacity(ticks as usize); let mut admission = Vec::new();')
        data=data.replace('let started = Instant::now();','let _allocation = super::allocations::read();let started = Instant::now();')
        data=data.replace('admission.push(started.elapsed().as_nanos());','let delta = super::allocations::diff(_allocation); alloc_admit.0+=delta.0; alloc_admit.1+=delta.1; admission.push(started.elapsed().as_nanos());')
        data=data.replace('all.push(elapsed);','let alloc=super::allocations::diff(_allocation); alloc_ticks.push((elapsed,alloc)); all.push(elapsed);')
        data=data.replace('let timing = json!({','let timing = json!({"allocation_admission":alloc_admit, "allocation_ticks":alloc_ticks,')
    (root/path.relative_to(src)).write_text(data)
args=['rustc','+1.98.0','--edition','2024','-C','opt-level=3','-L','dependency='+str(build/'deps'),'-L','native='+str(next(build.glob('build/blake3-*/out/*.lib')).parent)]
for crate in ['ech_sim','ech_core','serde','serde_json','blake3']:
    matches=list((build/'deps').glob(f'lib{crate}-*.rlib'))
    assert len(matches)==1,matches
    args+=['--extern',crate+'='+str(matches[0])]
subprocess.run(args+[str(root/'formation_movement_benchmark.rs'),'-o',str(root/'counter.exe')],check=True)
```

```powershell
python target/alloc.py E:/Project-Echelon/target/csv2/dbuild integrated
foreach ($case in 'mixed','mass','combat','loans') {
    & ./tools/formation_movement_profile.ps1 -Executable ./target/integrated/counter.exe -OutputDirectory ./target/counted -Divisions @(100,500,1000,2000) -Strategic $case -Support -Repeats 1 -Ticks 280
}
# For each earlier build, substitute original or fast for integrated.
foreach ($case in 'mass','mixed') {
    & ./target/integrated/counter.exe "--strategic=$case" --artillery --divisions=2000 --repeats=1 --ticks=280 "--output=./target/integrated/$case.json"
}
```

</details>
