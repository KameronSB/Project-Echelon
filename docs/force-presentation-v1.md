# Three-level force presentation and formation selection

The current modifier controls and compact shared-hex layout are described in
[Command-input compatibility](command-input-compatibility-v1.md). The evidence
below records the preceding three-level presentation milestone.

Project Echelon keeps the accepted blue/red counter artwork and inspector-first interface. This milestone is confined to presentation, input and inspection in `ech_app`. Movement, AI, hierarchy, scenario/map data, simulation cadence and dependencies are unchanged. Existing uncommitted work was retained; nothing was committed.

## Reproduced causes

The starting executable was built from the live working tree before implementation, saved separately, and run with the existing paused readability route. The baseline Tactical capture (archived as `force-presentation-v1/before/01-tactical-ui100.png`) shows the `6 stacks` browser replacing six local stacks. This is an actual Tactical-mode failure; an older report was not used as proof. The available baseline route's wider frame uses Macro, so it is not claimed as a reproduction of an unavailable supplied middle screenshot.

- Singleton rectangles were deliberately placed to the left/right of the occupied hex and below it; HQs used a separate upper slot. These were group slot rules applied even to singletons.
- Battalion projection added 0.7 world height above the terrain; HQ projection reused an offset mesh position. Neither projected the terrain-surface centre.
- Tactical `cull_overlaps` suppressed whole entries behind selected counters, HQs and pointer/obstacle rectangles. The displaced browser could itself find no free rectangle. This lost visible UnitId representation while the cache remained correct.
- Startup and growing pools stopped at 256. A deterministic 300-entry reconstruction publishes only 255 entries and identifies the exact 45 lost UnitIds; the new source-driven pool preserves all 300. This is a separately reproduced capacity defect, not the cause claimed for the small baseline encounter.
- Projection waited for camera projection updates but had no explicit dependency on propagated camera transforms. Terrain hover then cleared the counter's occupied-cell hover when UI capture was active.
- HQ double-click promotion had deliberately been removed from the current inspector-first implementation. Restoring only an inspector button would not restore the requested gesture.
- Removing suppression alone still left fully covered lower faces without a direct inspector path. The final overlap chooser addresses this separate access problem using current published geometry.
- The resized visual check exposed a local/global UI-priority mismatch after suppression was removed: map counters could draw over the inspector even though that panel blocked their clicks. The captured defect remains archived as `force-presentation-v1/resized-inspector-layer-before.png`. Blocking panel roots now have explicit global priorities above map counters; battle markers remain between counters and panels, and higher OOB/modal priorities are preserved.

The new opt-in probe also evaluates the archived placement/culling algorithm against exactly the same cached identities and camera poses. Its `legacy_*` sets are a reconstruction, distinct from the separately captured starting executable.

## Representation and interaction

| Level | Representation | Selection |
| --- | --- | --- |
| Tactical | Battalion/activity groups in each occupied microhex, genuine local stacks and individual physical HQs | Singleton single-click inspects its UnitId; group opens paged local members |
| Formations | Effective Regiment/Brigade/ad hoc or independent fallback membership, separated into bounded local neighbourhoods; physical HQs remain visible | Single-click opens exact local members; double-click or inspector Formation action selects the actual whole formation |
| Macro | One faction-specific total per loaded macro footprint, with separate Battalion and physical-HQ totals and existing Battalion-profile composition | Geographical inspection remains distinct from command formation selection |

A physical HQ single-click inspects that HQ. A second completed click selects its represented formation through the canonical formation-selection path. Effective subordinates are highlighted from a retained presentation cache, without replacing the selected UnitId roster. Dragging, a different stable target, or an intervening camera gesture cancels double-click recognition. Pooled entity identity is never the target identity. Existing visibility and command-admission restrictions apply.

Automatic thresholds use projected microhex diameter in UI logical pixels: Tactical enters Formations at 72 and returns at 88; Formations enters Macro at 36 and returns at 44. The wider summary faces obscured fractions near the former 22-pixel threshold in the first continuous capture; the final threshold transitions earlier, while explicit overrides retain all representations. Large jumps can pass directly to the appropriate level. Overrides cycle Auto, Macro, Formations, Tactical. The control labels the active representation. Terrain-only hides faction tint using the existing policy.

Membership and anchors are independent of the camera. Each local presence is keyed by faction, real formation and a stable member. A deterministic occupied seed covers the most remaining members within two hexes; coordinate order breaks ties. Each neighbourhood spans at most four hexes, so distant detachments remain separate. This joins nearby members across a one-cell gap without linking a chain across the map. Its anchor is an occupied hex nearest the integer axial centroid, with deterministic ties. Split groups retain local/known-current-total fractions; HQs never enter those denominators. Attachments and expiry use the current effective command graph. A parent with one direct Battalion and an attached three-Battalion Regiment shows `1/4`, while the child Regiment shows `3/3`: local numerators are disjoint, and each denominator describes the whole selected formation. Display-only groups create no HQs or authoritative units.

Singleton faces are centred on the projected terrain surface. Shared tactical entries and shared formation anchors use symmetric positions within a quarter hex side of their world anchor on each ground axis, then cap the projected displacement at 27 logical pixels. Their centres remain inside the occupied hex even when a dense view is forced. The root bounds include the artwork's border, HQ tab and staff. The same projected rectangles set the retained nodes and resolve input, with physical HQs taking matching drawing/picking priority. Normal off-screen culling remains. Optional labels and neighbouring counters no longer remove tactical groups; widget pools grow with cached source entries.

Dense and explicitly forced views can still overlap. The visible top face retains its usual gesture. The inspector's **Overlaps** action lists intersecting published groups in bounded pages, including HQ/formation overlaps and separate geographical macro keys. Selecting a row opens that group's exact current members. The chooser retains stable browse keys and revalidates current membership and visibility; it does not merge groups or create a command roster.

## Caching and cost

The existing revision-keyed macro cache now also builds local formation neighbourhoods and profile counts. Occupancy, loaded map, visibility, OOB structure, effective assignments and assignment expiry invalidate it. Camera motion only projects cached summaries. Tactical content and cached effective selection highlighting follow their own source revisions. Widgets and artwork remain retained across transitions. Detailed identity-set diagnostics run only when the evidence probe is enabled.

Final measurements are below. Times are median / p95 milliseconds in a debug build, including opt-in diagnostics. Formations samples come from the second continuous zoom sweep; Tactical and Macro samples are held views. The application schedule includes terrain and other UI work, so these are not isolated counter benchmarks or GPU timings.

| Scene | Tactical projection | Formations projection | Tactical app schedule | Formations app schedule | Macro app schedule |
| --- | ---: | ---: | ---: | ---: | ---: |
| Small V3 encounter, 14 physical units | 0.152 / 0.198 | 0.064 / 0.089 | 19.395 / 20.935 | 21.831 / 26.625 | 23.720 / 25.350 |
| Northern Italy V2, 78 physical units | 0.469 / 0.540 | 0.210 / 0.226 | 23.336 / 24.333 | 26.141 / 27.246 | 27.127 / 29.557 |

Camera-only source visits were zero and both source-cache generations remained at 1. V2's 68 Battalions produce 28 bounded local presences, alongside 10 physical HQs. During the measured zoom, 22..38 local counters were on-screen; the held Tactical view had 41 and Macro had six. Exact off-screen identities are recorded separately. The physical simulation unit counts remain 14 and 78 regardless of representation.

## Verification and evidence

### Regression and boundary checks

All required checks passed for this historical milestone. Its detailed check
records and intermediate failures remain locally under
`target/evidence-archive/presentation-captures-2026-10-03/force-presentation-v1/checks/`.
The [evidence index](../artifacts/counter-presentation-review/README.md) explains the curated review set and archive.

| Check | Result |
| --- | --- |
| Workspace formatting | Passed |
| Direct formatting of all 29 `include!` files | Passed |
| Workspace/all-targets build check | Passed |
| Workspace/all-targets/all-features Clippy with warnings denied | Passed |
| Workspace/all-targets tests | 1,214 passed; 0 failed; 3 pre-existing ignored |
| `ech_app macro` filter | 29 passed |
| `ech_app overview` filter | 21 passed |
| Standard `cargo build -p ech_app` | Passed; default executable rebuilt |

Workspace passes are 525 app, 70 core, 2 mapgen and 617 simulation tests. New coverage includes occupied negative-coordinate bounds, exact legacy suppression/capacity losses, genuine shared occupancy, immediate face geometry, stable double-clicks through regrouping, drag cancellation, covered-group inspection, visibility rejection, split and independent formations, ad hoc attachments, assignment expiry, parent/child denominators, profile reconciliation, cache invalidation and repeated hysteresis transitions.

Required commands:

```powershell
cargo fmt --all -- --check
$included = Get-Content target/evidence-archive/presentation-captures-2026-10-03/force-presentation-v1/checks/include-files.txt
rustfmt --edition 2024 --check @included
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
cargo test -p ech_app macro -- --nocapture
cargo test -p ech_app overview -- --nocapture
cargo build -p ech_app
```

The direct `rustfmt` command above uses the archived historical include-file
list as separate arguments; regenerate the list from current `include!` sources
when checking a later revision. Existing ignored tests depend on external V3 assets; they are reported separately from passes. No map generation was run because this milestone does not change map-generation code or data.

The normal `cargo build -p ech_app` built the starting executable. An intermediate build could not replace `target/debug/ech_app.exe` because the user's pre-existing application was running; it was not stopped by this task. The verification executable was built separately with:

```powershell
cargo rustc -p ech_app --bin ech_app -- -o target/force-presentation-native/ech_app.exe
```

Rustc emits two output-routing warnings for this alternate output path; workspace Clippy still runs with warnings denied. The native probe runs the actual Bevy renderer in a window using this executable.

At final verification the existing application was no longer running. A final standard `cargo build -p ech_app` passed and rebuilt `target/debug/ech_app.exe`; the temporary output-path workaround is not needed to use the delivered build.

```powershell
$env:ECH_FORCE_PRESENTATION_CAPTURE = 'target/presentation-captures/force-v3'
& target/force-presentation-native/ech_app.exe --scenario=italy-v3-defence-adequate
$env:ECH_FORCE_PRESENTATION_CAPTURE = 'target/presentation-captures/force-v2'
& target/force-presentation-native/ech_app.exe --scenario=italy
Remove-Item Env:ECH_FORCE_PRESENTATION_CAPTURE
```

### Native route and limits

The opt-in `ECH_FORCE_PRESENTATION_CAPTURE` route ran both the small V3 defensive encounter and the checked-in Northern Italy V2 scenario, paused throughout. Both exited 0 after 1,020 frames, with 1,018 exact UnitId reconciliations, 20 pointer/selection-persistence assertions and seven actual counter/panel paint-order checks. Tick stayed at zero, authoritative state remained equal to the starting snapshot and the command queue stayed empty. The archived `checks/native-results.json` records the original runs and log names.

The route exercises two zoom-out/zoom-in cycles, HQ and Battalion face-corner clicks, HQ double-click, drag cancellation, regimental summary double-click, the inspector overlap chooser, panning, resizing, UI scale 1.25 and terrain-only display. Every checked frame reconciles exact eligible UnitId sets against published and normally off-screen identities and compares computed UI bounds with published pick rectangles. Four projection checkpoints cover spawn, resize and both pan positions: maximum analytical singleton-centre error was 0.0000611 UI pixels; final UI rectangles agree within one UI pixel of Bevy's layout rounding. Paint-order checks compare actual `ComputedStackIndex` values for counter artwork, blocking panels and their text.

The GIF samples the first continuous zoom sweep; the matching CSV records every checked frame. Timing summaries exclude screenshots and nearby settling frames. They include diagnostic overhead and use a debug build on this workstation, with the user's existing application still running. They are presentation measurements, not a claim of reduced simulation entity count or universal frame rate.

Complete pointer press/hold/release sequences are injected through the production framework input path. Manual OS pointer gestures were not performed: the Windows computer-use native connection failed with pipe error 2. Genuine shared-hex occupancy, regrouping, effective attachments and expiry are covered by deterministic production-path tests; the native scenes are not modified to manufacture simulation fixtures.

The original 34 PNGs and 26-frame GIF per scene, exact membership CSVs and
summaries remain in the local raw archive. The original Tactical suppression and inspector-layer defect screenshots also
remain in that archive. For the later compact-counter implementation, see the
[current three-level zoom preview](../artifacts/counter-presentation-review/paused-zoom.gif),
[dense Formations access](../artifacts/counter-presentation-review/separate-presences.png) and
[reconciliation results](../artifacts/counter-presentation-review/results.json).

Visual review confirms that dense middle views can still partially obscure neighbouring fractions; explicit forced views can be denser still. The Overlaps action provides access to those separate groups without moving their world anchors. V3's native chooser opened a neighbouring formation; V2's opened physical HQ 1290. Fully covered targets and visibility changes also have deterministic regression coverage. Manual desktop gestures and GPU timing were not performed. The user's pre-existing running application was left untouched; the separate executable supplied the captures.

The reconstructed original suppression path drops up to six UnitIds in the small route and 28 in V2; the final representation reconciles all eligible IDs. The `before` directory preserves the initial reproduction and a separately named layer-defect image. `first-pass` is historical threshold-tuning evidence, not the delivered rendering.

## Changed files

This list describes the delta from the starting dirty working tree. The original
`changed-files.txt` and `artifact-manifest.txt` remain in the local archive;
they record 23 source/document files and the full historical evidence set.

| File | Change |
| --- | --- |
| `crates/ech_app/src/main.rs` | Register the retained Formations layer. |
| `crates/ech_app/src/overview.rs` | Three modes, projected-size hysteresis, labels and overrides. |
| `crates/ech_app/src/macro_units.rs` | Effective local neighbourhoods, occupied anchors, exact profile counts and cache tests. |
| `crates/ech_app/src/macro_overview_ui.rs` | Compact composition, consistent transform ordering and cached selection outlines. |
| `crates/ech_app/src/formation_overview_ui.rs` | New retained local presence layer, current geometry, inspector and stable formation gestures. |
| `crates/ech_app/src/units.rs` | Uncapped initial capacity, cached effective formation highlights, within-hex world offsets. |
| `crates/ech_app/src/units/micro_stacks.rs` | Surface-centred placement, bounded shared stacks, complete representation, matching pick priority and diagnostics. |
| `crates/ech_app/src/selection.rs` | Canonical guarded formation selection, complete stable-target gestures, actual occupied-cell hover and retained overlap keys. |
| `crates/ech_app/src/counter_hover.rs` | Delayed hints and dismissal across all three levels. |
| `crates/ech_app/src/operational_ui.rs` | Local formation inspection identity. |
| `crates/ech_app/src/operational_ui/local_inspector.rs` | Exact local members/fractions, paged overlap choices, explicit whole-formation action and visibility checks. |
| `crates/ech_app/src/operational_ui/unit_inspector.rs` | Return from a selected physical counter to its overlapping local groups. |
| `crates/ech_app/src/ui_theme.rs` | Shared global priorities for blocking panels and battle markers. |
| `crates/ech_app/src/toolbar.rs` | Keep the command toolbar above map counters. |
| `crates/ech_app/src/clock.rs` | Clock panel drawing priority only; clock behaviour and cadence unchanged. |
| `crates/ech_app/src/defensive.rs` | Defensive controls drawing priority only. |
| `crates/ech_app/src/command_cards.rs` | Keep the command-card track above map counters. |
| `crates/ech_app/src/combat.rs` | Match battle-marker drawing priority to its existing pointer priority. |
| `crates/ech_app/src/counter_ui_probe.rs` | Wire the opt-in verification route. |
| `crates/ech_app/src/force_presentation_probe.rs` | Continuous paused zoom, pointer sequences, final widget geometry, identity reconciliation and timings. |
| `docs/architecture.md` | Link the current representation and gesture contract. |
| `docs/zoom-macro-unit-overview-v1.md` | Identify superseded two-level behaviour. |
| `docs/force-presentation-v1.md` | Causes, implementation, evidence, verification and next milestone. |
| `artifacts/counter-presentation-review/` | Small current review set; historical captures, baseline defects and manifests remain in the ignored local archive. |

## Next separate milestone: formation relocation

Stop here before implementing relocation. The next milestone is an explicit authoritative simulation command for a formation destination layout centred on its HQ, oriented to the requested facing, preserving regimental cohesion. Destination admission, bounds/capacity, movement ownership and rejection semantics must be resolved transactionally at that command boundary. Presentation selection and zoom gestures must never relocate a formation.
