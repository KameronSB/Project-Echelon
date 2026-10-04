# Inspector-first counters and macro force totals

Project Echelon keeps the accepted blue/red artwork, physical HQ labels and
tactical readiness bars. This milestone changes geographical aggregation and
inspection in `ech_app`. It changes no simulation rules, scenario forces,
terrain, rivers, command hierarchy or tick cadence. Bevy remains pinned to
0.19.0; the workspace minimum Rust version remains 1.95.

## Causes established in the live code

The previous macro renderer opened its 440-by-396 map membership panel on hover
when unpinned. That panel and its Browse control also became counter blockers.
Physical HQ rectangles, other pointer surfaces and accepted counter rectangles
could suppress local formation-presence rows. A fixed pool of 32 widgets imposed
a separate capacity limit. The original cache still retained their members.

The reproduced before view shows the friendly nine-battalion presence moved
behind a `+1 rows/9 BN` browser control while its physical DIV HQ remains drawn.
This establishes overlap suppression in the captured encounter; the 32-widget
cap was confirmed in code and tested separately, not blamed for that screenshot.

Three actual HQ click paths promoted the physical unit into formation selection:
the tactical counter, legacy stack row and terrain fallback. The fallback also
used HQ double-click cadence to select descendants. The old terrain-selected
stack tray was another independent floating membership path. Updating only the
counter widget would have left those behaviours active.

## Interaction

- A singleton battalion or physical HQ selects its stable UnitId and opens the
  existing unit inspector. An HQ's explicit **Formation** action inspects its
  own represented formation; ordinary clicking no longer promotes it.
- A genuine group or overflow opens paged local members in the existing
  inspector viewport. Individual rows select actual UnitIds. **Back** returns
  from a unit to the retained local browse scope.
- A macro total opens local members for that macro and faction. **Formations**
  retains the existing local/total fractions and exposes separate **Local
  members** and **Whole formation** actions. **Select local BN** is explicit
  and excludes HQs. Browsing does not create an order roster or issue commands.
- **Centre** and **Zoom micro** are explicit camera actions. Unit selection
  persists across zoom changes and moves between summaries with occupancy.
- Ordinary hover is a non-interactive, at-most-three-line hint, delayed by
  350 milliseconds and bounded to 260 logical pixels. It contains identity,
  role/activity and concise readiness. Click, camera motion, disappearance and
  mode changes dismiss it. A dismissed target requires leaving and re-entering
  before its hint returns. Details and diagnostics remain in inspectors.

The inspector uses the existing input surface and clipped, scrollable viewport.
Member pages contain three rows; formation pages retain scrolling for their
longer fraction explanations. The page size lives in
`operational_ui::LOCAL_INSPECTOR_PAGE_SIZE`.
The old floating stack producer and its predictive pointer blocker are retired.
Macro counter hits use current projected rectangles; transparent layer roots
and tooltip artwork do not capture empty screen space.

## Totals, anchors and retained presentation

Each known occupied macro/faction has one map total. Its main number is the
unique locally occupied non-HQ battalion count. A separate `HQ n` line appears
when physical HQs are present. HQ-only areas say `HQ only`; empty areas have no
counter. Totals use a neutral force symbol and receive no formation echelon.
Macro totals omit readiness bars; tactical bars keep their existing derivation.

The source remains `MacroUnitCache`, keyed by stable macro and faction IDs.
Current authoritative occupancy supplies one position per UnitId, including
reserves, travelling and routed battalions. Effective attachments partition
formation fractions without parent/child duplication. HQs do not enter either
battalion fraction or import their distant subordinates. The existing faction
knowledge boundary filters all summaries and inspector members.

Anchors use the complete loaded macro footprint, including partial edge macros,
and the shared map coordinates. A single faction is centred on that anchor;
multiple factions use stable compact vertical slots ordered by their IDs.
Neither visible-unit distribution nor camera position affects membership or
anchor. Off-screen anchors are culled without edge clamping.

All tactical combat and physical-HQ faces hide in macro mode. Optional labels,
HQ geometry and other totals do not suppress an occupied macro's representation.
The retained pool follows the actual source key set, replacing the fixed cap.
Camera movement projects existing widgets without membership scans, hierarchy
traversal or counter image creation. Diagnostics record projected overlap and
complete occlusion for checking dense views.

Auto retains the existing 22/28 projected-pixel hysteresis and explicit view
overrides. Controls report the active representation: **Auto — Tactical** or
**Auto — Macro totals**. Both layers resolve from the same current-frame mode
before drawing and hit testing. Terrain-only behaviour is unchanged.

Central appearance settings remain in `counter_style.rs`: tactical 64-by-34,
physical HQ 104-by-36, and force total 112-by-36 logical pixels. The additional
HQ line updates native text without recreating its retained face image.

## Reproduce

From `E:\Project-Echelon`, with the existing local V3 package:

```powershell
cargo build -p ech_app
cargo run -p ech_app -- --scenario=italy-v3-defence-adequate
```

The paired timing route uses the same paused scenario, camera route, logical
window sizes, UI scales, debug profile and machine before and after:

```powershell
$env:ECH_COUNTER_READABILITY_CAPTURE = 'target/presentation-captures/inspector-after'
& .\target\debug\ech_app.exe --scenario=italy-v3-defence-adequate
Remove-Item Env:ECH_COUNTER_READABILITY_CAPTURE
```

The separate acceptance route injects Bevy pointer events through production
counter and inspector hit testing. It does not represent manual OS gestures:

```powershell
$env:ECH_INSPECTOR_CAPTURE = 'target/presentation-captures/inspector-acceptance'
& .\target\debug\ech_app.exe --scenario=italy-v3-defence-adequate
Remove-Item Env:ECH_INSPECTOR_CAPTURE
```

The ordinary V3 scenario has a separate, read-only overview audit. It checks
all its occupied keys at zoom scales 4 and 5, then at UI scale 1.25 in a
1280-by-800 logical window:

```powershell
$env:ECH_INSPECTOR_CAPTURE = 'target/presentation-captures/inspector-overview-audit'
$env:ECH_INSPECTOR_OVERVIEW_AUDIT = '1'
& .\target\debug\ech_app.exe --scenario=italy-v3
Remove-Item Env:ECH_INSPECTOR_CAPTURE
Remove-Item Env:ECH_INSPECTOR_OVERVIEW_AUDIT
```

The before source was clean at `0b33c87279c7c27a7b86d3bd98cb77f053c7d65c`.
Its standard executable and source snapshot were preserved before rebuilding.
The acceptance specimen for absent cases is explicitly labelled presentation
data and uses the production widgets; no authoritative forces are added.

## Verification record

The standard debug executable was built with `cargo build -p ech_app` after
the pre-existing game process released its file lock. All final checks passed:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed. |
| `rustfmt --edition 2024 --check` on all 29 `include!` files | Passed; exact file list is in `checks/summary.log`. |
| `cargo check --workspace --all-targets` | Passed. |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed after correcting a test initializer warning. |
| `cargo test --workspace --all-targets` | 1,187 passed: app 498, core 70, map tools 2, simulation 617. Three existing tests remain ignored. |
| `cargo test -p ech_app micro_stack -- --nocapture` | 17 passed. |
| `cargo test -p ech_app macro -- --nocapture` | 19 passed. |
| `cargo test -p ech_app overview -- --nocapture` | 10 passed. |
| `cargo test -p ech_app counter -- --nocapture` | 21 passed. |
| `cargo test -p ech_app inspector -- --nocapture` | 38 passed. |
| `cargo test -p ech_app hover -- --nocapture` | 14 passed. |

An earlier application run caught an overly strict floating-point assertion in
the new tooltip bounds test; it now permits 0.001 pixel rounding. Initial
Clippy output and the clean final rerun are both retained.

### Native evidence

The final standard executable passed both production capture routes:

- Automated Bevy pointer gestures selected the physical DIV HQ, clicked a
  genuine macro group, switched member/formation tabs, paged and selected an
  actual member. No floating member panel appeared. The three-row inspector
  page and its controls were inspected at full-window size.
- Six automatic threshold crossings, pan away/back, UI scale 1.25, resizing
  and terrain-only mode preserved selection, cache generations, canonical
  anchors and exact authoritative state. Command queues remained empty.
- The adequate encounter reconciled **A: 9 BN + 1 HQ; B: 3 BN + 1 HQ**.
  The unmodified ordinary V3 scenario reconciled **34 BN + 5 HQ per faction**
  across all six occupied macro/faction keys at scales 4 and 5 and after the
  small-window/UI-scale change. No key was suppressed or completely covered.
  The configured 1.25 UI scale resolves to 0.9375 in the 1280-by-800 window
  through the existing responsive scaling policy; native display scale was 1.5.
- Dense-view corner overlaps remain: up to three counter pairs in the resized
  audit. Full-window inspection found their symbols, BN/HQ numbers and exposed
  click areas readable. This is not a claim that every counter rectangle is
  disjoint at the furthest supported zoom.
- HQ-only counters use a labelled production-widget fixture; the scenario's
  actual authoritative forces were unchanged.

The historical HQ inspector capture and all original acceptance, ordinary-V3,
before/after captures and logs are preserved locally under
`target/evidence-archive/presentation-captures-2026-10-03/inspector-macro-totals-v1/`.
See the [evidence index](../artifacts/counter-presentation-review/README.md) for current review images and archive scope.

### Comparable timing observations

The preserved before executable and final standard executable ran sequentially
on the same machine with no other game or compiler running. Both used the
unchanged readability probe route, paused adequate encounter, debug build,
camera positions, logical window sizes and UI scales. An earlier baseline
recording with another game running was replaced and is not used here.

Inter-frame time, median / p95 in milliseconds:

| Route segment | Before | After |
| --- | ---: | ---: |
| Tactical | 26.564 / 28.303 | 25.723 / 27.901 |
| Macro | 29.203 / 30.621 | 29.013 / 31.607 |
| Pan return | 29.283 / 30.402 | 29.693 / 31.547 |
| Resized | 29.103 / 30.492 | 29.161 / 35.161 |

This single pair does not establish an optimisation. The resized tail was
higher after the change. Schedule-wall samples, all route segments, machine
details and raw CSVs are in the archived `inspector-macro-totals-v1/README.md`
and its adjacent run directories.
The initial substantive micro counter update measured 426 microseconds before
and 322 after (one observation each). Both runs retained micro/macro cache
generation 1 and reported zero camera-only micro source visits over frames
150 through 900. Macro membership rebuilds remained absent. These observations
support the cache boundary, not a general frame-time improvement claim.

The original same-scene Tactical and Macro before/after pairs remain in that
local archive. The later compact shared-hex [before](../artifacts/counter-presentation-review/before-shared.png)
and [after](../artifacts/counter-presentation-review/after-shared.png) belong to the subsequent milestone.

## Changed files

Paths below are relative to `crates/ech_app/src`:

| Files | Change |
| --- | --- |
| `macro_units.rs`, `macro_overview_ui.rs` | Unique combat member lists, retained force totals, stable faction slots, current geometry for picking, overlap diagnostics and regression tests. |
| `counter_style.rs` | Force-total size, neutral symbol and separate retained HQ text. Accepted tactical/HQ face styling is preserved. |
| `counter_hover.rs`, `units.rs` | Shared brief delayed hints, click/drag suppression and physical-unit summary text. |
| `units/micro_stacks.rs`, `selection.rs` | Singleton selection, grouped inspector routing, retired floating tray and visibility validation in terrain selection. |
| `operational_ui.rs`, `operational_ui/local_inspector.rs` | Existing inspector hosts local members and formation fractions with explicit selection actions. |
| `operational_ui/unit_inspector.rs` | Explicit physical HQ formation action, locate/zoom and back-to-local actions. |
| `overview.rs`, `toolbar.rs`, `command_lines.rs`, `oob_panel.rs` | Active representation labels, inspection context, preserved selections and removal of unused old browser adapters. |
| `counter_ui_probe.rs`, `inspector_macro_probe.rs`, `counter_readability_probe.rs` | Opt-in production interaction/audit route; existing paired route only receives the new empty content field. |

Documentation changes: this file, `docs/architecture.md`, and supersession notes
in `docs/counter-readability-v1.md` and
`docs/tactical-operational-counter-ui-v1.md`. Full evidence, analysis and check
logs are now preserved under the ignored local archive noted above. There are no changes in
`ech_core`, `ech_sim`, `ech_mapgen`, map assets, Cargo manifests or the lockfile.

## Remaining manual checks

Native captures inject Bevy input, so they do not establish OS mouse/trackpad
behaviour. On the normal executable, verify these gestures:

1. Hover then click an infantry counter and a physical HQ. Confirm only the
   matching physical unit is selected, the brief hover disappears and remains
   quiet until the pointer leaves, and **Formation** is an explicit action.
2. Drag the camera with the pointer over counters and release. Confirm no
   accidental unit selection. Pan away/back and cross Auto thresholds repeatedly.
3. In a genuine tactical multi-member stack, click the group/overflow, page
   through all members in the inspector and select a later member. Paused V3
   startup places units in distinct cells, so the native scenario capture does
   not exercise that crowded tactical gesture; focused grouping/overflow tests
   cover the data and selection paths.
4. Click a macro total; inspect members and local formation fractions. Use
   **Local members** versus **Whole formation**, then locate a chosen unit.
   Confirm clicks/scrolling in the inspector cannot issue terrain orders.
5. Repeat at UI scales 1 and 1.25 and after resizing, including terrain-only
   mode. Run the encounter at accelerated speed and follow a selected moving
   unit across a macro boundary. Its stable identity must stay selected while
   the local counts change.

The pre-existing selected-terrain diagnostic readout can overlap the defensive
panel at small sizes; it is outside this counter/inspector milestone. No
worldwide clustering or guarantee for unsupported extreme zooms is added.
