# Project Echelon · Designer and simulation measurements

## Retained UI

The [headless fixture](../../../crates/ech_app/src/ux_measurements.rs) drives
real Bevy controls and the frame-boundary handler. It changes a design and
changes it back, then compares the whole simulation to the starting state.
The standard test runs both countries. Timing uses Country A, 100 open/close
pairs, 200 slot replacements and 500 idle updates per view. The small case
has 16 saved designs and four factories. The large case has 1,024 designs,
10,000 factories and 32 production lines. Each design has 25 light artillery
Battalions. The new one has five Brigades and a paid staff company.

Each measurement uses elapsed time around an update. Updates per second
exclude rendering. Idle checks compare the full ordered set of UI node IDs.
Rust allocation requests (including reallocations) and requested bytes come
from a separate instrumented worker. Each pair must match its own digest,
sample counts and entity counts. The workers used the integrated editor
during implementation, before final legacy rebuild and labeling changes.
The earlier interface had a permanent palette. The fixtures have different
command structures, so their design digests should differ.

[Prior data](../production-formation-ux-v1-1/retained-after.json) ·
[V2 data](retained-after.json) · [Method](../../../tools/measure_retained_ux.py)

| Run | Phase | n | p50 ms | p95 | p99 | Max | Updates/s | Requests/update | KiB/update |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|
| V1.1 large | closed | 500 | 0.0906 | 0.1380 | 0.1911 | 0.3336 | 10936 | 20.5 | 3.8 |
| V1.1 large | library close | 100 | 0.2021 | 0.2969 | 0.3952 | 0.4009 | 4767 | 19.5 | 3.7 |
| V1.1 large | library open | 101 | 0.2565 | 0.3653 | 0.5158 | 0.5441 | 3750 | 205.1 | 26.4 |
| V1.1 large | library idle | 500 | 0.0937 | 0.1445 | 0.1844 | 0.4670 | 10437 | 19.4 | 3.7 |
| V1.1 large | library page | 200 | 0.3121 | 0.4458 | 0.4997 | 0.5318 | 3193 | 184.4 | 7.1 |
| V1.1 large | library search | 100 | 0.7648 | 1.1992 | 1.3257 | 1.5181 | 1221 | 71.5 | 4.7 |
| V1.1 large | library clear | 100 | 0.3288 | 0.4631 | 0.5190 | 0.5424 | 2990 | 185.9 | 7.5 |
| V1.1 large | designer back | 100 | 0.7289 | 1.1752 | 1.2583 | 1.3997 | 1303 | 184.4 | 7.1 |
| V1.1 large | designer open | 101 | 0.8646 | 1.2112 | 1.3552 | 1.9355 | 1150 | 828.3 | 64.6 |
| V1.1 large | designer idle | 500 | 0.0982 | 0.1590 | 0.1892 | 0.3078 | 9901 | 19.4 | 3.7 |
| V1.1 large | designer focus | 200 | 0.7923 | 1.2166 | 1.3118 | 1.3749 | 1248 | 546.5 | 37.2 |
| V2 small | closed | 500 | 0.1031 | 0.1586 | 0.2229 | 0.6281 | 9452 | 22.5 | 4.0 |
| V2 small | library close | 100 | 0.2509 | 0.3608 | 0.3919 | 0.4729 | 3865 | 22.6 | 4.0 |
| V2 small | library open | 101 | 0.3075 | 0.4148 | 0.5287 | 2.4743 | 3063 | 215.3 | 11.1 |
| V2 small | library idle | 500 | 0.1026 | 0.1633 | 0.1933 | 0.3362 | 9690 | 21.5 | 3.9 |
| V2 small | library page | 200 | 0.3231 | 0.5268 | 0.6399 | 1.0223 | 2785 | 201.5 | 7.7 |
| V2 small | designer back | 100 | 0.4436 | 0.7751 | 0.8314 | 0.9743 | 2012 | 201.7 | 7.9 |
| V2 small | designer open | 101 | 0.4682 | 0.7546 | 0.8504 | 3.0334 | 1883 | 391.4 | 28.8 |
| V2 small | designer idle | 500 | 0.0997 | 0.1452 | 0.1683 | 0.2010 | 10017 | 21.5 | 3.9 |
| V2 small | designer focus | 200 | 0.6569 | 0.9174 | 1.3175 | 1.7463 | 1477 | 401.6 | 25.3 |
| V2 small | designer popup idle | 500 | 0.1061 | 0.1604 | 0.1910 | 0.3128 | 9573 | 21.5 | 3.9 |
| V2 small | designer popup | 200 | 0.6796 | 0.9849 | 1.1344 | 1.2158 | 1428 | 648.9 | 49.0 |
| V2 small | designer replace | 200 | 0.6476 | 0.9000 | 0.9971 | 1.3108 | 1504 | 452.5 | 29.2 |
| V2 large | closed | 500 | 0.1015 | 0.1523 | 0.1976 | 0.2633 | 9655 | 22.5 | 4.0 |
| V2 large | library close | 100 | 0.2390 | 0.3526 | 0.4026 | 0.4030 | 4052 | 22.6 | 4.0 |
| V2 large | library open | 101 | 0.3066 | 0.4148 | 0.4584 | 0.5187 | 3223 | 221.4 | 26.9 |
| V2 large | library idle | 500 | 0.0961 | 0.1383 | 0.1671 | 0.2126 | 10422 | 21.5 | 3.9 |
| V2 large | library page | 200 | 0.3403 | 0.4627 | 0.5177 | 0.5592 | 2916 | 201.5 | 7.7 |
| V2 large | library search | 100 | 0.7957 | 1.0715 | 1.1877 | 1.4044 | 1230 | 76.5 | 4.9 |
| V2 large | library clear | 100 | 0.3388 | 0.4515 | 0.4797 | 0.4923 | 2870 | 202.9 | 8.1 |
| V2 large | designer back | 100 | 0.4942 | 0.7314 | 0.8329 | 0.9133 | 1946 | 201.5 | 7.7 |
| V2 large | designer open | 101 | 0.5070 | 0.7057 | 0.7552 | 1.1169 | 1919 | 390.6 | 26.7 |
| V2 large | designer idle | 500 | 0.0941 | 0.1495 | 0.1970 | 0.6205 | 10220 | 21.5 | 3.9 |
| V2 large | designer focus | 200 | 0.6374 | 0.9029 | 1.0060 | 1.4111 | 1528 | 401.6 | 25.2 |
| V2 large | designer popup idle | 500 | 0.0987 | 0.1457 | 0.1733 | 0.5515 | 10001 | 21.5 | 3.9 |
| V2 large | designer popup | 200 | 0.6291 | 0.8644 | 0.9548 | 1.1209 | 1554 | 648.9 | 49.0 |
| V2 large | designer replace | 200 | 0.5951 | 0.7988 | 0.8615 | 0.9680 | 1639 | 452.5 | 29.1 |

Peak timed process working set was 18.86 MiB
for V1.1 and 18.79 MiB for V2. The large
editor's opening cost went from 828 to 391 allocation requests. Opening
a context picker costs another 649 requests. The library's median open
time increased from 0.257 to 0.307 ms. Idle updates still include core
scheduling and input work. No per-establishment entity enters the simulation.

## 20,000 physical units

One untimed validation and one timed release trial per case. Each uses
2,000 Divisions, includes 64 design revisions, specialists, industrial
production and equipment, then delivers 280 ticks. Mixed active samples begin
with movement in the index. Other cases use the fixture's own active interval. Timings exclude admission, injected control
loss, verification and rendering. The table measures ticks per second.

| Case | Active ticks | p50 ms | p95 | p99 | Max | Ticks/s | Last active tick | Outcome |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| mixed | 209 | 9.193 | 33.984 | 41.697 | 56.552 | 82.0 | 209 | 20000 arrived |
| combat | 128 | 0.752 | 31.151 | 34.961 | 55.072 | 125.6 | 128 | 1000 combats completed |
| shortage | 70 | 8.781 | 13.862 | 21.330 | 21.330 | 116.9 | 280 | 48 issue ticks |
| burst | 70 | 5.080 | 6.800 | 35.585 | 35.585 | 177.5 | 280 | 20000 peak issue |

The mixed case admitted 20,000 active orders, including 10,000 strategic
redeployments. All arrived by tick 209. Admission used 23,000 searches and
5,371,630 visited nodes. Movement ticks used zero additional searches.
All non-timing fields except the final design-bearing digest matched the
[earlier workers](../equipment-production-v1/headless.json). The two passes
within each new case agreed on authority and work. See [raw results](observations.json)
for each timing series, ammunition, equipment and physical work counters.
See [rendered measurements](performance.md) for FPS and working sets.
