# Project Echelon retained UI measurements

The [probe](../../../crates/ech_app/src/ux_measurements.rs) runs the real Production and Designer plugins in a headless Bevy app with a 1920 × 1080 window, scale 1, a synthetic two-country roster and the ordinary frame-boundary command handler. It supplies enabled opening buttons and sends button interactions directly. The native runs separately exercise pointer hit testing, layout, the strategic strip and the renderer. These CPU measurements exclude those systems. Updates per second cannot be interpreted as rendered FPS.

| Fixture | Factories | Supply | First infantry line | Additional idle lines | Published 5 × 5 artillery Divisions |
|---|---:|---:|---:|---:|---:|
| Small | 4 | 3 | 1 | 0 | 16 |
| Large | 10,000 | 1,000 | 9,000 | 31 | 1,024 |

- Both fixtures start at tick zero. The ordinary regression runs the smaller case as Country A and the larger as Country B. Timed workers use Country A for both. They compare the whole state before and after every complete sequence, validate equipment and check the command queue is empty.
- Each idle phase samples 500 updates and requires identical widget entities. Each opening includes the first use and 100 further openings. Exit and return actions have 100 samples. Factory decrement/increment, library page and group focus each have 200 samples. Percentiles use nearest rank. Button lookup, test setup, release frames and assertions are outside the sampled update.
- The new grouped control alternates between 8,750 and 9,000 factories 100 times. Each action must change the allocation by 250 and keep the line's Switch button alive. The library search uses a single text event for “Division 1023”, verifies the matching entry outside the first page, then clears the filter. Both new checks run on the large case.
- [The Windows measurement tool](../../../tools/measure_retained_ux.py) runs the optimized test executable once and then a separate counting build linked against the same libraries. The counting worker delegates to the system allocator in a disposable copy, leaving the workspace's unsafe-code prohibition intact. Calls and bytes count allocation, zeroed allocation and reallocation requests during sampled updates, across all worker threads. The report checks workload size, allocated entity indices and starting authority digest between workers. The `entities` field counts reserved Bevy entity indices, including reusable slots. The peak is the timed process working set across both fixtures, including setup, cloned states, test harness and checks.
- The host was shared with development builds. Timings are observations. The regression gates use state, bounded controls and stable identities.

## Reproduction

The [baseline](retained-before.json) used detached e9595e0 with only the test registration, probe and measurement tool added. Omit the two blocks marked V1.1 when using the older controls. The baseline probe's SHA-256 was `aaff41db2759811d0d2299b3b0de0c709b1a476202cc15b6e19eec15c33d119c`. The development checkout uses both blocks. Use 64-bit Windows, Rust 1.98.0 and Python 3.13 with the locked dependencies available offline.

```powershell
$build = 'E:/Project-Echelon/target/pca/profile-build'
$env:ECH_V3_ASSET_DIR = 'E:/Project-Echelon/map-generation/output/northern-italy-v3'
cargo test --release --offline --locked -j2 -p ech_app --target-dir $build ux_measurements -- --include-ignored --test-threads=1 --nocapture
cargo test --release --offline --locked -j2 -p ech_app --target-dir $build -- --include-ignored --test-threads=1 ux_measurements:: designer_artillery_context halt_remains_available marker_hit_testing overlapping_battles stack_tray_paging overview_wheel_keeps --nocapture
python tools/measure_retained_ux.py $build docs/evidence/production-formation-ux-v1-1/retained-after.json
```
