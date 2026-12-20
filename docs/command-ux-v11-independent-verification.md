# Command UX V1.1 independent simulation verification

## Reproduction and authority

The reference is `b67f60074f39a6dc24277708a74e7f13953eb7c9`. The independent workload loads the installed Northern Italy V3 map and constructs a fresh Manual Free Play campaign for each case. It creates all command structures at runtime, obtains the controlled country's authority, serializes ordinary command submissions through the public command API, and advances the actual fixed ticks. Unit positions, territory, membership, combat results and deployment plans all follow the ordinary simulation. Native pointer coverage is reported separately by the integration lead.

| Baseline case | Side A | Side B |
| --- | --- | --- |
| Corps of two divisions, march and hold | 93 ticks to arrival | 43 ticks to arrival |
| Author defensive line after arrival, advance 400 ticks | 18 assigned, 0 aligned, 0 physical position changes, 18 retained leases | 18 assigned, 0 aligned, 0 physical position changes, 18 retained leases |
| Active Division march, report to idle Corps | Pending relocation, terminal Rejected(Expired), parent unchanged | Same |
| Completed Division march, report to idle Corps | Pending relocation, terminal Rejected(Expired), parent unchanged | Same |
| Ordinary idle Army march, no owned line | 32/32 members physically arrive | 32/32 members physically arrive |
| Two independent roots, ordinary batch | 2 distinct assemblies, 20/20 physical members arrive | Same |

The baseline handoff retry expires at 96 ticks. These measurements observe the terminal state at tick 180 after the request. The Corps frontline occupies eight effective friendly frontage cells. Assigning 18 Battalions to that responsibility while none of them occupy their assigned targets reproduces the reported hold authority conflict. A settled coverage count of eight aligned Battalions covers each of the eight frontage cells. The remaining members can hold reserve or depth positions depending on the existing policy and available capacity.

The direct idle Army and direct two-root movement APIs already admitted orders on this map. The reported failure required the client command entry points or previously retained subordinate ownership, as verified by the corresponding hierarchy and interaction routes.

The independent opt-in test exercises both countries, the real continuous sequence of march, ReportTo, explicit Join, physical deployment, V leave owned line, repeated march and authored line, membership additions/removals while a parent march remains held, temporary loan protection, a real adjacent battle reached through ordinary movement, a concurrent manual order, pending combat transfer cancellation and stale same-roster Join supersession. Every sampled tick of the transition worker validates the movement/reservation, destination intent and combat indexes and compares against a state restored through the production save codec and the V3 supply environment. The completed position and duty assertions use actual stable Battalion IDs and their coordinates.

## Paired performance method

The same transition benchmark and instrumented reviewed-march example are built with offline, locked Rust 1.98.0 release flags against the reference and candidate production sources. ABBA pairs use preserved executables, three repetitions per pass and no competing builds or application captures. Timed simulation intervals measure `advance_one_tick`. The restored twin, assertions, evidence encoding and index validation occur outside the timed call. Transition command timings include the ordinary serialized public country submission. The reviewed-march worker uses an unmeasured warmup, then verifies repeated state, physical arrivals, stable work, background units and checkpoint continuation. Its eight largest ticks per repeat record backlog, movement route nodes/searches, command-summary work and HQ reservation visits after timing ends. Whole-process working set and sampled private bytes include setup, replay, evidence and output. Sampling is approximately every 20 ms and cannot identify every short transient allocation.

The focused mixed march consists of 200 active Divisions (2,000 physical members) among 20,000 total units, without changing any other benchmark case or terrain. That workload isolates the previously published mixed-march maximum spike. The comparison analyzer requires exact authorities and work for unaffected idle Army, multi-root and mixed-march cases and within-build repeat equality for all transitions. Changed duties naturally have different outcomes between revisions.

## Independent corrected acceptance

On the integrated corrected simulation the release integration worker completed all four opt-in tests with zero failures. Both countries have all eight effective frontage cells physically held after a completed Corps march, 18 assigned Battalions, and no retained relocation lease among those Battalions. The independent Division's active and held report-only transfers complete and retain their nine-member march ownership. The continuous workflow uses a destination Corps of two independently commanded Regiments, permitting additional physical occupancy after an explicit Join (one aligned incoming Battalion for Side A, four for Side B). It then withdraws the owning Corps from its line, marches again and physically deploys five incoming Division Battalions onto the re-authored line for each country. Division administrative parentage is preserved. The attachment test removes exactly one Battalion's old parent-march authority, leaves the other 17 original Battalion leases intact, does not silently admit a later attachment to the march, and protects an unrelated active battle group loan. The combat test physically marches a Battalion to the occupied boundary, submits an ordinary attack, and confirms the pending transfer and cancellation preserve its engagement and another Battalion's manual movement. The stale review test submits a later same-roster march and confirms that the older reviewed Join is rejected without changing the newer lease or any authority.

These release preparation and correctness commands ran in the isolated checkout.

```powershell
$env:RUSTUP_TOOLCHAIN = '1.98.0'
$env:ECH_V3_ASSET_DIR = 'E:/Project-Echelon/map-generation/output/northern-italy-v3'
cargo fmt --all -- --check
cargo build --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --test command_ux_v11_regression --target-dir $build
$test = Get-ChildItem "$build/release/deps" -Filter 'command_ux_v11_regression-*.exe' | Sort-Object LastWriteTime -Descending | Select-Object -First 1
& $test.FullName --ignored --nocapture --test-threads=1
```

For the baseline build use the same example sources on `b67f600` and omit the new assertion test target. Preserve executable files for both revisions before changing production sources. A checked-out file's last-write timestamp must reflect a changed source so Cargo correctly rebuilds the library when reusing the target directory. The final reference and final candidate were separately compiled and passed their respective baseline/corrected observations.

## Paired measured results

Rust 1.98.0 (`88d9e12ae`), x86_64 Windows MSVC, AMD Family 25 Model 33, 24 logical processors. The installed `northern_italy.echmap` SHA-256 is `3b308e27b27e0a1d53fa4faba0e823193668a3b7d89199a032aecc1dc12e891c`. All eight ABBA workers exited successfully. The [machine-readable summary](evidence/command-ux-v11-stabilisation/sim-summary.json) contains stable outcomes, exact digest/work checks, full quantiles, worst tick work and executable hashes.

Timing cells are median / p95 / p99 / maximum in milliseconds. Transition statistics pool six samples per country and build (three repetitions in each ABBA window). Six-sample admission and preview p95/p99 are sample maxima. Each tick metric pools the actual tick calls of the matching cases.

| Transition | Country | Reference preview | Candidate preview | Reference admission | Candidate admission |
|---|---|---:|---:|---:|---:|
| held-front | SideA | n/a | n/a | 0.585/0.960/0.960/0.960 | 2.964/3.839/3.839/3.839 |
| held-front | SideB | n/a | n/a | 0.575/0.590/0.590/0.590 | 6.943/7.114/7.114/7.114 |
| active-transfer | SideA | 0.007/0.015/0.015/0.015 | 0.009/0.030/0.030/0.030 | 0.010/0.017/0.017/0.017 | 0.521/0.600/0.600/0.600 |
| active-transfer | SideB | 0.007/0.008/0.008/0.008 | 0.007/0.016/0.016/0.016 | 0.009/0.011/0.011/0.011 | 0.511/0.758/0.758/0.758 |
| held-transfer | SideA | 0.005/0.006/0.006/0.006 | 0.007/0.008/0.008/0.008 | 0.009/0.011/0.011/0.011 | 0.498/0.513/0.513/0.513 |
| held-transfer | SideB | 0.005/0.008/0.008/0.008 | 0.007/0.014/0.014/0.014 | 0.008/0.009/0.009/0.009 | 0.482/0.775/0.775/0.775 |
| idle-army | SideA | 8.943/9.051/9.051/9.051 | 8.615/11.389/11.389/11.389 | 8.820/9.146/9.146/9.146 | 8.675/11.441/11.441/11.441 |
| idle-army | SideB | 9.427/12.766/12.766/12.766 | 9.242/11.281/11.281/11.281 | 9.423/11.674/11.674/11.674 | 9.285/10.398/10.398/10.398 |
| multi-root | SideA | 1.792/1.874/1.874/1.874 | 1.756/1.782/1.782/1.782 | 1.697/1.726/1.726/1.726 | 1.629/1.730/1.730/1.730 |
| multi-root | SideB | 2.452/2.511/2.511/2.511 | 2.394/2.511/2.511/2.511 | 2.347/2.396/2.396/2.396 | 2.313/2.542/2.542/2.542 |

| Transition | Country | Reference fixed ticks | Candidate fixed ticks |
|---|---|---:|---:|
| held-front | SideA | 0.002/0.072/0.081/0.778 | 0.053/0.677/0.814/2.410 |
| held-front | SideB | 0.002/0.037/0.058/0.623 | 0.062/0.681/0.816/6.219 |
| active-transfer | SideA | 0.003/0.036/0.051/0.055 | 0.002/0.033/0.051/0.056 |
| active-transfer | SideB | 0.003/0.036/0.050/0.059 | 0.002/0.039/0.055/0.100 |
| held-transfer | SideA | 0.002/0.034/0.045/0.067 | 0.002/0.029/0.046/0.109 |
| held-transfer | SideB | 0.002/0.035/0.042/0.054 | 0.002/0.031/0.051/0.123 |
| idle-army | SideA | 0.003/0.042/0.061/1.697 | 0.003/0.043/0.068/2.179 |
| idle-army | SideB | 0.003/0.037/0.059/1.741 | 0.003/0.045/0.073/1.757 |
| multi-root | SideA | 0.002/0.025/0.043/1.740 | 0.002/0.024/0.043/1.748 |
| multi-root | SideB | 0.002/0.026/0.051/1.761 | 0.002/0.032/0.053/1.769 |
| continuous | SideA | n/a | 0.001/0.073/0.114/1.063 |
| continuous | SideB | n/a | 0.002/0.093/0.143/4.120 |

The baseline never completed the continuous workflow, so there is no reference tick window for it. The newly successful frontline admission spends 8 route searches per country, visiting 903 nodes in Side A and 2,558 in Side B. Reference admission performed zero routes because it left the relocation leases intact. Subsequent candidate deployment spends 9 searches/909 nodes and 16 searches/4,541 nodes, respectively, including actual defensive and HQ movement work. The reference spent none. The two-root batch admits 20 physical members in each case, examines 1 existing inbound reservation on Side A and 10 on Side B, and produces zero fixed-tick routing. Shared/local searches and nodes and all final authority/work are exactly equal on the reference and candidate. All four unaffected idle-Army and multi-root case digests and work match across builds. Successful report-only transfers complete the ordinary transactional hierarchy update. Reference requests expired.

### Mixed movement spike

| ABBA worker | Active ticks (ms) | Peak working set (MiB) | Sampled private bytes (MiB) |
|---|---:|---:|---:|
| reference-a | 1.064/5.258/6.016/31.117 | 177.07 | 174.63 |
| candidate-a | 1.057/5.106/5.318/26.246 | 176.50 | 174.69 |
| candidate-b | 1.079/5.278/5.731/24.439 | 177.05 | 175.35 |
| reference-b | 1.053/5.130/5.580/25.413 | 177.13 | 175.06 |

The mixed workload retains 2,000 actual arrivals, release tick 200, zero ending movement backlog, 69,200 proposal routing nodes and 500 searches (200 shared, 300 local, zero fallback), zero matching inbound reservations and zero fixed-tick route searches. All 281 canonical trace samples are identical through all four runs. The trace SHA-256 is `6363cfa59c1dd034511a30124d715ef35650f555c5623b0a216dda876bc82234`. The largest tick in each of the twelve timed repeats is tick zero. Every one has 2,000 active orders, 18,000 command-summary unit evaluations, zero movement route queries, zero HQ reservation visits and zero frontline reconciliations. The largest measured ticks consistently coincide with initial command-summary processing. No route or reservation work is recorded in those ticks. No new full-roster or repeated routing work is introduced in this fixed workload. Largest measured active ticks are lower in both candidate windows, while reverse-order p95 and p99 rise slightly. Peak resident/private memory is stable across this workload. The data do not establish a universal latency guarantee. Active combat renderer memory and browser filtering are independently profiled in the integrated presentation evidence.

| Transition worker | Peak working set (MiB) | Sampled private bytes (MiB) |
|---|---:|---:|
| reference-a | 24.00 | 15.88 |
| candidate-a | 24.27 | 15.81 |
| candidate-b | 24.00 | 15.92 |
| reference-b | 23.98 | 15.99 |

Run the identical pair after preserving the two example executables from each source tree. `$measurement` is a new output directory. Paths below designate preserved reference and candidate binaries.

```powershell
& ./tools/command_ux_v11_transition_profile.ps1 -ReferenceExecutable $referenceTransition -CandidateExecutable $candidateTransition -ReferenceMixedExecutable $referenceMixed -CandidateMixedExecutable $candidateMixed -OutputDirectory $measurement -MapDirectory $env:ECH_V3_ASSET_DIR -Repeats 3
python tools/analyse_command_ux_v11_transition.py $measurement
```

The [full measurement archive](evidence/command-ux-v11-stabilisation/simulation.zip) contains the timing, memory and digest traces. The report includes paired summaries with relative evidence paths. Focused strict Clippy passed on the final corrected `command_ux_v11_benchmark`, `formation_movement_benchmark` and `command_ux_v11_regression` targets using `cargo clippy --offline --locked --release -p ech_sim --example command_ux_v11_benchmark --example formation_movement_benchmark --test command_ux_v11_regression --target-dir $build -- -D warnings`.
