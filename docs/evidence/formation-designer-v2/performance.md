# Project Echelon · Rendered measurements

## Editor at 1920 × 1080, 100%

The release client runs the artillery lesson with the clock paused. We
recorded 200 successive intervals before opening the library, in the library
and after saving the 25-Battalion design. FPS uses total elapsed time. The
working set is the whole session's peak, sampled every 200 ms. It includes
loading and screenshots. V1.1 figures come from its [archived run](../production-formation-ux-v1-1/observations.json).
The interface, establishment and fixture contents differ. These are
observations on a shared Windows machine, with another game open.

| Build | View | p50 ms | p95 | p99 | Max | FPS | Session peak MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| V1.1 | map | 6.217 | 7.128 | 7.851 | 10.166 | 160.00 | 672.5 |
| V1.1 | library | 6.195 | 7.469 | 8.383 | 9.646 | 159.96 | 672.5 |
| V1.1 | designer | 6.155 | 7.605 | 8.082 | 9.663 | 160.09 | 672.5 |
| V2 | map | 6.208 | 7.480 | 8.069 | 8.389 | 160.02 | 743.6 |
| V2 | library | 6.182 | 7.592 | 8.225 | 11.080 | 160.28 | 743.6 |
| V2 | designer | 6.200 | 7.223 | 7.763 | 7.795 | 160.29 | 743.6 |

## Paired 20,000-unit mixed movement and zoom

Both release builds ran the same synthetic Original scenario on the same
machine. Each ran 900 frames, 368 fixed ticks and 4,800 four-unit stacks.
Support and redeployment were enabled. The script checks map and executable
hashes, authority, physical work, representation visits, view counts and
peaks. No discarded simulation time or backlog is allowed. The active
movement phase is the short period following admission. The whole movement
phase also contains settled frames. The designer is closed in these probes.

| Build | Phase | Frames | p50 ms | p95 | p99 | Max | FPS | RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| V1.1 | movement.active | 24 | 67.695 | 143.670 | 148.162 | 148.162 | 14.41 | 1143.8 |
| V2 | movement.active | 24 | 67.871 | 142.546 | 150.349 | 150.349 | 14.32 | 1118.1 |
| V1.1 | movement | 63 | 15.374 | 117.755 | 148.162 | 148.162 | 25.66 | 1143.8 |
| V2 | movement | 63 | 15.509 | 119.473 | 150.349 | 150.349 | 25.49 | 1118.7 |
| V1.1 | combat | 63 | 10.546 | 75.376 | 82.529 | 82.529 | 37.82 | 1152.1 |
| V2 | combat | 63 | 10.325 | 72.399 | 75.878 | 75.878 | 39.36 | 1128.6 |
| V1.1 | wheel | 71 | 19.672 | 43.663 | 55.127 | 55.127 | 43.39 | 1118.9 |
| V2 | wheel | 71 | 19.503 | 44.156 | 60.786 | 60.786 | 43.48 | 1084.0 |
| V1.1 | strategic | 149 | 7.157 | 10.190 | 14.678 | 37.099 | 129.68 | 1012.4 |
| V2 | strategic | 149 | 7.726 | 10.970 | 20.316 | 38.119 | 119.35 | 969.4 |

Peak process working set for the full trial was 1166.8 MiB before
and 1149.0 MiB after. The active window reached 19,300
moving units with 297 visible faces. Both runs had
19,300 movement searches and
171,645 visited nodes. Both recorded authority digests matched across builds.

Large active formations remain expensive. The limited active sample and
concurrent desktop activity preclude a speedup claim. Use the
[raw observations](observations.json) for the full phase breakdown, including
separate main-thread, update, post-update and simulation timing. Allocation
counts and headless measurements are [reported separately](headless.md).

## Reverse-order check

The first pair had a larger difference in strategic view than in active
movement. I repeated the same 900-frame probe with V2 first. Both pairs
passed the same workload and authority checks. V1.1's strategic rate went
from 129.68 to 117.09 FPS across the two runs. V2 went from 119.35 to
124.05 FPS. The order of the results reversed. Wheel input remained close
to 43.5 FPS in all four traces. Active movement remained the bottleneck.
V2 ran at 14.32 and 13.71 FPS against 14.41 and 14.29 FPS on V1.1.

| Build | Phase | Frames | p50 ms | p95 | p99 | Max | FPS | RSS MiB |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| V2 | movement.active | 24 | 71.678 | 145.262 | 158.750 | 158.750 | 13.71 | 1108.2 |
| V1.1 | movement.active | 24 | 67.568 | 142.431 | 153.490 | 153.490 | 14.29 | 1118.6 |
| V2 | movement | 63 | 15.049 | 144.184 | 158.750 | 158.750 | 24.93 | 1108.2 |
| V1.1 | movement | 63 | 13.078 | 123.161 | 153.490 | 153.490 | 25.78 | 1119.9 |
| V2 | combat | 63 | 10.482 | 72.480 | 77.773 | 77.773 | 38.96 | 1117.3 |
| V1.1 | combat | 63 | 10.553 | 72.665 | 76.001 | 76.001 | 38.79 | 1130.4 |
| V2 | wheel | 71 | 19.944 | 42.811 | 57.651 | 57.651 | 43.50 | 1082.5 |
| V1.1 | wheel | 71 | 19.311 | 43.152 | 55.403 | 55.403 | 43.52 | 1085.2 |
| V2 | strategic | 149 | 7.643 | 9.586 | 14.782 | 39.714 | 124.05 | 967.8 |
| V1.1 | strategic | 149 | 8.113 | 10.290 | 15.808 | 41.242 | 117.09 | 970.7 |

The reverse-order full-session peaks were 1,145.5 MiB for V2 and 1,148.9 MiB for V1.1.
