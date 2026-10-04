# Formation Relocation and Deployment v1 evidence

Captured on 4 October 2026 from the actual Bevy application with the unchanged
Northern Italy V2 scenario. These are framework cursor and `ButtonInput`
sequences through production picking, buttons, the command queue and ordinary
clock. They are **not manual OS pointer tests**: Windows Computer Use discovery
failed with native pipe error 2. The user's pre-existing application was preserved.

- [Destination/facing preview](preview.png): the selected Division's existing
  physical HQ, nine actual Battalions and three real Regiment areas. Teal dashed
  destinations are distinct from current blue counters.
- [All participants arrived](arrived.png): all ten admitted participants physically
  at their exact destinations, with their three Regiment cohorts retained.
- [Rejected destination](rejected.png): specific HQ destination requirements,
  disabled confirmation and unchanged authoritative state.
- [Later manual override](manual-override.png): retained stalled plan, released HQ,
  ordinary remaining movement, and available cancellation after reinspection.

The route double-clicked the physical 2nd Division HQ (1490), selected formation
130 through the canonical path, opened Reposition Formation, tried an invalid
destination and used Escape to cancel the draft without leaving the session.
It then previewed HQ `(-9,-3)` with grid facing East, confirmed while paused,
observed queued/accepted feedback, selected Speed 3 and resumed ordinary travel.
The HQ was first observed arrived at tick **31**; completion of all **10**
participants was first observed at tick **76**. A second admitted relocation
was cancelled through its button. A third was superseded for the physical HQ
by a normal single-click then right-click manual move; later ticks did not
reclaim that unit. Double-clicking the HQ reopened the inspectable stalled plan.

[Assertions](assertions.txt) retain exact admitted stable IDs, Regiment identities,
destinations, routes, preview/admission equality, paused non-mutation, queue
feedback, cancellation and manual-release checks. The [authoritative trace](authoritative-trace.csv)
retains every recorded row with physical positions, retained targets, participant
status, plan status, ownership, ordinary order status and order source. Sampling
is after each rendered frame's clock work, so observed tick boundaries can skip
intermediate ticks. Repeated full order debug strings were compacted into status
and source columns; original full traces and captures remain under
`target/relocation-verification/native-final/`.

The three production UI previews took **13,073 / 10,491 / 10,093 microseconds**,
with **172 candidate cells and 10 route searches** each, visiting **691 / 553 /
553 route nodes**. This is debug-build CPU planning on this workstation alongside
the user's existing application, separate from movement execution or GPU timing.
The complete native route took 37.034 seconds and exited 0.

The same executable also passed the existing normal-Italy native regression:
**23 checkpoints**, exit 0, covering Ctrl HQ selection, all three views and exact
counter membership, resize, Corps/Army creation, invalid mixed sources, and the
existing Ctrl-right attachment guard. That guard prevents movement; no recovered
Ctrl-right attachment command exists. Raw regression evidence is in
`target/relocation-verification/regression-final-source/`.

These four 2880×1620 PNGs are losslessly compressed; their RGB pixels were checked
against the renderer captures. [Results and hashes](results.json) identify the
verified executable and screenshots. No map/scenario assets were regenerated.

Exact build and equivalent direct launches:

```powershell
cargo rustc -p ech_app --bin ech_app -- -o E:/Project-Echelon/target/relocation-verification/bin/ech_app.exe
$env:ECH_RELOCATION_CAPTURE = 'target/relocation-verification/native-final'
& target/relocation-verification/bin/ech_app.exe --scenario=italy
Remove-Item Env:ECH_RELOCATION_CAPTURE
$env:ECH_COMMAND_INPUT_CAPTURE = 'target/relocation-verification/regression-final-source'
$env:ECH_COMMAND_INPUT_NORMAL_SOURCES = '1'
& target/relocation-verification/bin/ech_app.exe --scenario=italy
Remove-Item Env:ECH_COMMAND_INPUT_CAPTURE,Env:ECH_COMMAND_INPUT_NORMAL_SOURCES
```

The alternate output preserves the running application. Rustc's two expected
output-routing warnings concern `-o`; normal Clippy is checked separately.
Recorded launches used `Start-Process -WindowStyle Hidden` with the same executable,
arguments and environment, redirected stdout/stderr, and a retained process handle
to record the actual child exit code.
