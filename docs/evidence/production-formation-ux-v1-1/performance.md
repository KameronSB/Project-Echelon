# Project Echelon · UI and movement measurements

The largest gain came from reusing factory controls. With 10,000 factories and 32 lines, the median single-step edit fell from 2.075 to 0.148 ms, with about 1,311 versus 129 allocation requests per edit. Assigning 250 in one click took 0.141 ms. Opening the richer library rose from 0.185 to 0.257 ms and opening the five-column editor from 0.397 to 0.865 ms. The editor made about 828 allocation requests per open, up from 334. The cost is concentrated in changing views. Large-design idle medians were 0.096 and 0.098 ms.

Measurements used 64-bit Windows, a Ryzen 9 5900X with 24 logical processors, Rust 1.98.0 and locked release builds. These are individual runs on a shared machine. Schedules and loading varied. The evidence supports functional and work-count checks, with no fixed timing threshold.

## Rendered interface

Final client at 1920 × 1080, 100%, paused Free Play lesson fixtures. Each cell comes from 200 successive frame intervals at the indicated guide step. The first two rows share a session. The final three share a second session that ends with 25 artillery Battalions in the editor. FPS uses total sampled elapsed time. It reflects the observed frame pacing near 160 FPS. The session peak samples the process working set every 200 ms and includes loading, screenshots and the other phases in that process.

| View | p50 ms | p95 ms | p99 ms | Max ms | FPS | Session peak MiB |
|---|---:|---:|---:|---:|---:|---:|
| Map before Production | 6.213 | 7.339 | 7.742 | 8.633 | 159.77 | 657.0 |
| Production | 6.218 | 7.454 | 7.843 | 8.542 | 160.24 | 657.0 |
| Map before Templates | 6.217 | 7.128 | 7.851 | 10.166 | 160.00 | 672.5 |
| Templates | 6.195 | 7.469 | 8.383 | 9.646 | 159.96 | 672.5 |
| Designer | 6.155 | 7.605 | 8.082 | 9.663 | 160.09 | 672.5 |

## Movement at 20,000 units

The archived Equipment Production client and the final executable each ran 900 rendered frames on the same Northern Italy map. The runs used support and strategic redeployment, 4,800 four-unit stacks and 368 ticks. Both matched the map, initial and final authority digests, phase tick counts, views, visits and peak battles. Neither recorded discarded time or a backlog. The table separates the 24-frame active window, including the last arrival, from the longer movement phase that includes settled frames.

| Phase | Build | Frames | p50 ms | p95 ms | p99 ms | Max ms | FPS | Phase RSS MiB | Peak live entities |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| movement.active | V1 | 24 | 67.278 | 143.402 | 145.262 | 145.262 | 14.68 | 1137.7 | 55742 |
| movement.active | V1.1 | 24 | 59.238 | 128.782 | 136.651 | 136.651 | 15.94 | 1107.9 | 55754 |
| movement | V1 | 63 | 17.390 | 110.560 | 145.262 | 145.262 | 25.88 | 1138 | 55742 |
| movement | V1.1 | 63 | 12.938 | 107.525 | 136.651 | 136.651 | 28.82 | 1108.2 | 55754 |
| combat | V1 | 63 | 9.988 | 70.321 | 91.502 | 91.502 | 40.74 | 1148.1 | 48163 |
| combat | V1.1 | 63 | 9.267 | 74.038 | 94.367 | 94.367 | 41.48 | 1117.8 | 48175 |
| strategic | V1 | 149 | 6.288 | 8.506 | 34.589 | 37.253 | 143.48 | 978.8 | 46093 |
| strategic | V1.1 | 149 | 6.696 | 9.450 | 12.690 | 36.762 | 137.35 | 949.9 | 46105 |
| wheel | V1 | 71 | 18.614 | 41.017 | 52.097 | 52.097 | 46.45 | 1111.3 | 57986 |
| wheel | V1.1 | 71 | 18.213 | 37.823 | 49.897 | 49.897 | 48.53 | 1082.8 | 57998 |

**Active movement remains slow.** Admission alone rose from 354.5 to 392.0 ms in this pair. [The stress driver](../../../crates/ech_app/src/timing_capture/scale.rs) issues 19,300 orders synchronously, including 9,600 redeployments, in the Last schedule. Both runs searched 19,300 routes and visited 171,645 nodes. Moving this spike out of the active-frame distribution matters. It is a separate stall. Peak sampled working sets across all phases were 1,165.6 and 1,133.8 MiB.

| Active frame mean, ms | V1 | V1.1 |
|---|---:|---:|
| Simulation batch | 15.853 | 15.118 |
| Update | 32.658 | 30.624 |
| PostUpdate | 31.451 | 28.691 |
| Micro refresh | 13.225 | 12.131 |
| Macro refresh | 15.432 | 14.275 |
| Formation projection | 0.336 | 0.325 |

These scopes overlap. On the candidate, the simulation batch averaged 15.12 ms and the two counter refreshes averaged 12.13 and 14.28 ms. [Micro stacks](../../../crates/ech_app/src/units/micro_stacks.rs) revisit changed identities and dirty their source and destination stacks. [Macro summaries](../../../crates/ech_app/src/macro_units.rs) retract and reaggregate touched formations and regions. Both builds recorded 234,625 micro and 178,375 macro visits in the active window, 16 image writes and zero newly added roots. The measured costs point to command admission and large synchronized movement updates. The two short runs do not establish a speedup from the interface. The scope here leaves routing and refresh algorithms intact.

Four further simulation workers with 2,000 Divisions ran 280 ticks each. Every non-timing output matched [the prior workers](../equipment-production-v1/headless.json). [Observations](observations.json) include per-workload timing distributions and executable digests. The helper analyses each binary as the first input in a separate invocation, so both raw side labels say `baseline`. The enclosing before/after keys and hashes identify them.

## Panel CPU and allocations

See the [test design and reproduction](retained-ui.md), [before](retained-before.json) and [after](retained-after.json). The optimized Bevy test harness omits the renderer. Its actions time one update. Idle phases require stable widget identities across 500 updates. A separate instrumented process measures mean allocation requests and requested bytes per update. This covers the plugins and harness together, including reallocations. Live heap size and allocation counts in the rendered stress test were not measured. The timed worker's peak working set across both fixture sizes was 19.30 MiB before and 18.86 MiB after.

The V1.1 retained measurement preceded the last keyboard, wheel, label and guide refinements and a library helper extraction. The final executable supplied the native frame measurements above. The shared machine also ran builds during some headless samples. Compare the larger changes and work counts with more confidence than small differences in tail latency.

### Four factories, 16 designs

| Action | Build | N | p50 ms | p95 ms | p99 ms | Max ms | Calls per update | Bytes per update |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| closed | V1 | 500 | 0.088 | 0.125 | 0.149 | 0.197 | 19.4 | 3747 |
| closed | V1.1 | 500 | 0.069 | 0.141 | 0.169 | 0.185 | 20.5 | 3875 |
| production close | V1 | 100 | 0.146 | 0.202 | 0.266 | 0.269 | 21.1 | 4400 |
| production close | V1.1 | 100 | 0.246 | 0.420 | 0.447 | 0.480 | 22.8 | 5816 |
| production open | V1 | 101 | 0.178 | 0.252 | 0.318 | 0.617 | 108.8 | 9713 |
| production open | V1.1 | 101 | 0.333 | 0.498 | 0.544 | 1.318 | 278.7 | 24678 |
| production idle | V1 | 500 | 0.089 | 0.129 | 0.159 | 0.224 | 18.4 | 3619 |
| production idle | V1.1 | 500 | 0.072 | 0.126 | 0.144 | 0.171 | 19.4 | 3748 |
| factory edit | V1 | 200 | 0.209 | 0.271 | 0.314 | 0.420 | 97.5 | 6446 |
| factory edit | V1.1 | 200 | 0.125 | 0.171 | 0.230 | 0.299 | 67.0 | 6359 |
| library close | V1 | 100 | 0.155 | 0.209 | 0.232 | 0.234 | 18.5 | 3662 |
| library close | V1.1 | 100 | 0.203 | 0.307 | 0.328 | 0.463 | 19.5 | 3759 |
| library open | V1 | 101 | 0.182 | 0.256 | 0.269 | 0.504 | 145.5 | 9763 |
| library open | V1.1 | 101 | 0.240 | 0.339 | 0.372 | 0.668 | 199.1 | 10870 |
| library idle | V1 | 500 | 0.089 | 0.124 | 0.140 | 0.176 | 18.4 | 3620 |
| library idle | V1.1 | 500 | 0.092 | 0.144 | 0.191 | 0.402 | 19.4 | 3747 |
| library page | V1 | 200 | 0.235 | 0.315 | 0.400 | 0.498 | 135.4 | 6423 |
| library page | V1.1 | 200 | 0.311 | 0.475 | 0.536 | 0.716 | 184.4 | 7278 |
| designer back | V1 | 100 | 0.347 | 0.534 | 0.579 | 0.652 | 135.9 | 8876 |
| designer back | V1.1 | 100 | 0.671 | 1.176 | 1.290 | 1.333 | 185.1 | 12200 |
| designer open | V1 | 101 | 0.403 | 0.478 | 0.579 | 0.799 | 338.9 | 29422 |
| designer open | V1.1 | 101 | 0.817 | 1.212 | 1.305 | 1.873 | 830.8 | 77017 |
| designer idle | V1 | 500 | 0.097 | 0.135 | 0.164 | 0.297 | 18.4 | 3620 |
| designer idle | V1.1 | 500 | 0.095 | 0.141 | 0.166 | 0.279 | 19.4 | 3747 |
| designer focus | V1 | 200 | 0.572 | 0.829 | 0.922 | 0.981 | 375.3 | 19509 |
| designer focus | V1.1 | 200 | 0.777 | 1.239 | 1.328 | 1.390 | 546.5 | 38357 |

### 10,000 factories, 1,024 designs

| Action | Build | N | p50 ms | p95 ms | p99 ms | Max ms | Calls per update | Bytes per update |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| closed | V1 | 500 | 0.091 | 0.131 | 0.149 | 0.240 | 19.4 | 3748 |
| closed | V1.1 | 500 | 0.091 | 0.138 | 0.191 | 0.334 | 20.5 | 3876 |
| production close | V1 | 100 | 1.166 | 1.764 | 2.052 | 2.334 | 22.9 | 19844 |
| production close | V1.1 | 100 | 0.826 | 1.426 | 1.575 | 1.726 | 23.7 | 11420 |
| production open | V1 | 101 | 1.210 | 1.763 | 2.075 | 3.595 | 1336.9 | 108464 |
| production open | V1.1 | 101 | 1.112 | 1.697 | 1.832 | 2.463 | 1287.9 | 98637 |
| production idle | V1 | 500 | 0.104 | 0.139 | 0.164 | 0.303 | 18.4 | 3619 |
| production idle | V1.1 | 500 | 0.089 | 0.134 | 0.166 | 0.264 | 19.4 | 3747 |
| factory edit | V1 | 200 | 2.075 | 2.828 | 3.187 | 3.470 | 1311.4 | 31552 |
| factory edit | V1.1 | 200 | 0.148 | 0.203 | 0.231 | 0.295 | 129.4 | 10527 |
| grouped allocation | V1.1 | 200 | 0.141 | 0.209 | 0.252 | 0.338 | 134.4 | 10839 |
| library close | V1 | 100 | 0.161 | 0.220 | 0.248 | 0.286 | 18.5 | 3636 |
| library close | V1.1 | 100 | 0.202 | 0.297 | 0.395 | 0.401 | 19.5 | 3759 |
| library open | V1 | 101 | 0.185 | 0.256 | 0.360 | 0.367 | 145.5 | 9768 |
| library open | V1.1 | 101 | 0.257 | 0.365 | 0.516 | 0.544 | 205.1 | 26998 |
| library idle | V1 | 500 | 0.094 | 0.141 | 0.209 | 0.250 | 18.4 | 3619 |
| library idle | V1.1 | 500 | 0.094 | 0.144 | 0.184 | 0.467 | 19.4 | 3747 |
| library page | V1 | 200 | 0.263 | 0.412 | 0.470 | 0.610 | 135.4 | 6418 |
| library page | V1.1 | 200 | 0.312 | 0.446 | 0.500 | 0.532 | 184.4 | 7275 |
| library search | V1.1 | 100 | 0.765 | 1.199 | 1.326 | 1.518 | 71.5 | 4774 |
| library clear | V1.1 | 100 | 0.329 | 0.463 | 0.519 | 0.542 | 185.9 | 7714 |
| designer back | V1 | 100 | 0.366 | 0.500 | 0.576 | 0.591 | 135.4 | 6421 |
| designer back | V1.1 | 100 | 0.729 | 1.175 | 1.258 | 1.400 | 184.4 | 7300 |
| designer open | V1 | 101 | 0.397 | 0.577 | 0.686 | 0.819 | 334.1 | 21411 |
| designer open | V1.1 | 101 | 0.865 | 1.211 | 1.355 | 1.935 | 828.3 | 66120 |
| designer idle | V1 | 500 | 0.096 | 0.130 | 0.156 | 0.235 | 18.4 | 3619 |
| designer idle | V1.1 | 500 | 0.098 | 0.159 | 0.189 | 0.308 | 19.4 | 3747 |
| designer focus | V1 | 200 | 0.599 | 0.788 | 0.845 | 0.872 | 375.3 | 19463 |
| designer focus | V1.1 | 200 | 0.792 | 1.217 | 1.312 | 1.375 | 546.5 | 38108 |
