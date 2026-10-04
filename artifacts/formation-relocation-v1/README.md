# Formation Relocation and Deployment v1 evidence

Captured on 4 October 2026 from the normal Northern Italy **V2** application.
Input was framework-injected cursor/ButtonInput through production picking,
buttons, command admission and the ordinary clock. **Manual OS gestures were
not tested.** No participant positions/orders or simulation ticks were assigned
by the probe, and no scenario/map assets were changed.

- [Preview](preview.png): existing Division HQ, nine actual Battalions, three
  real Regiment areas, grid-facing buttons and proposed dashed destinations.
- [Travel](travel.png): ordinary movement and separate Battalion/HQ progress.
- [Final deployment](arrived.png): all ten admitted participants physically at
  their exact retained targets.
- [Rejected destination](rejected.png): specific reason, unavailable confirmation
  and unchanged authoritative state.
- [In-transit cancellation](cancelled.png): actual positions retained; only owned
  unfinished routes/leases cleared, without restoring stale orders.
- [Later manual override](manual-override.png): released HQ never reclaimed and
  retained plan still inspectable after further ticks.

The route used formation 130 and physical HQ 1490, chose `(-9,-3)` facing **E**,
confirmed while paused and resumed at ordinary Speed 3. HQ arrival was first
observed at tick **31**; all nine Battalions and the HQ completed at
tick **77**. A second admitted plan advanced physically before cancellation;
a third yielded its HQ to a manual right-click move. See exact positions,
destinations, states and owners in the [authoritative trace](authoritative-trace.csv)
and [assertions](assertions.txt). Sampling occurs after a rendered frame's clock
work and may skip intermediate ticks.

The final relocation probe passed **29 checkpoints**, exited **0**, and took
**35.1846769s**. The same executable passed **23** existing native selection/hierarchy
checkpoints, exit **0**. This covers Ctrl HQ selection, all three force views,
exact membership, resize, Corps/Army creation, mixed-source rejection and the
existing Ctrl-right attachment guard. The manual macro-counter-click/member-list
interaction remains unconfirmed; the guard is not a new attachment command.

Three explicit UI previews took **12971 / 10922 / 9725 microseconds** in this debug run:
**172 candidates and 10 route searches** each, visiting **691 / 553 / 531 nodes**.
These are CPU planning observations, separate from movement/rendering/GPU time.
The [manifest](results.json) records exact commands, results, executable and
screenshot hashes. All six PNGs preserve the renderer's RGB pixels losslessly.

Raw native output is under `target/relocation-completion/native-relocation-final/`;
the input regression is under `target/relocation-completion/native-regression-final/`.
Both directly launched the ordinary `target/debug/ech_app.exe --scenario=italy`
after `cargo build -p ech_app`, using the optional diagnostic capture switches
documented in the [implementation report](../../docs/formation-relocation-v1.md).
That report contains all changed files, limits and the five-step manual test.
