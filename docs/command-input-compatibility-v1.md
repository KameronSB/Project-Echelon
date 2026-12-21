# Command input compatibility and compact counter access

For current controls see the [advance and transfer walkthrough](tactical-formation-ai-v12.md)
and the [command guide](command-ux-performance-v1.md).
Whole-command hostile clicks show an order, a review or a reason for refusal.
An out-of-sector target can be reviewed through the superior. Confirm the
new scope separately. For selected physical Battalions, Ctrl-right on a
friendly command portrait or exposed HQ opens a temporary attachment
review. Choose the named HQ when counters overlap. Returning a loan
restores its organic reporting relationship. Normal selection, roster
drag/drop and inspector actions remain available.

Right-click orders a march or advance. Ctrl-right changes reporting or
reviews joining a friendly line. V reviews withdrawal and U requests
independence. The Ctrl-right history and capture results below describe V1.

Project Echelon retains the accepted blue/red counter artwork, inspector-first
selection and Tactical / Formations / Macro views. This work repairs presentation
and input adapters. The separate [Formation Relocation and Deployment v1](formation-relocation-v1.md)
milestone now adds the HQ-centred, facing-aware, regiment-preserving destination
command while preserving this input contract.

## Follow-up: grouping controls and evidence cleanup

The grouping actions now have visible **Create Corps** and **Form Army** labels.
Local/stack browsing keeps a grouping-only command panel for the retained
selection, with source counts and instructions. Browsed members do not become
command sources. Movement controls remain hidden during local browsing. The
panel has room for rejection text, and command-card drawing and picking use the
same clearance above it.

To group formations:

1. In the OOB, click an independent formation's name, then Ctrl-click the other
   independent formation rows. Alternatively, Ctrl-select their physical HQs.
   Battalion counters and a summary's local occupants are not whole formations.
2. Click **Create Corps** for at least two eligible independent formations, or
   **Form Army** to preserve selected Corps and create missing Corps as needed.
3. If unavailable, hover or click the labelled action to read its reason. A
   mixed selection containing physical Battalions must be corrected explicitly.

Standard Italy starts with a defensive operation owned by the 1st Division
(formation 110). The UI now uses the existing authoritative operational-conflict
predicate before enabling hierarchy actions. Select that formation's line and
use **Defence: Enable / Disable** to release its defence responsibility when
regrouping is intended. Pausing the clock does not release command responsibility;
the UI does not cancel it automatically. Offensive objectives, fallback and
reserve responsibilities keep their existing admission rules.

In standard Italy, Independent Regiment 112, Independent Brigade 115 and the
2nd/3rd Divisions 130/140 are free grouping sources at startup. For example,
select the Independent Regiment, Independent Brigade and 2nd Division, then
Create Corps. Select that Corps and the 3rd Division to Form Army. The small
defence encounters contain only one friendly independent formation; their
organic Regiments are not additional independently commandable sources.

Seven focused regressions were added for real Italy eligibility, explicit
defence disable, exact grouped children, browsing with retained sources,
invalid Battalion selection, labelled button bounds and command-card clearance.
Their execution status is recorded below separately from the earlier milestone.

### Follow-up verification

| Command/check | Result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check` on all 31 included Rust files | Passed |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets --no-run` | Passed; all test executables compiled |
| `cargo build -p ech_app` | Passed |
| `cargo test --workspace --all-targets` | Blocked before test startup; stopped after 120 seconds |
| `cargo test -p ech_sim runtime_corps_creation -- --nocapture` | Compiled, then blocked before test startup; stopped |
| Native normal-Italy pointer route | Launch blocked before application startup; no assertions or screenshots produced |
| `git diff --check` | Passed |

Newly compiled executables remained at zero CPU before entering their test/main
entry point, including a minimal program that only prints one line. Direct
execution outside the sandbox also stalled. An unchanged `ech_core` binary ran
four existing negative-coordinate tests successfully; this does not verify the
new grouping changes. The full suite and seven new regressions are therefore
**not reported as passed**, and the new toolbar has not had a rendered visual
check. The additional macro/overview filters were not repeated after the same
executable-startup failure. Local results are in `target/grouping-usability-checks/`.
The earlier successful runs below describe the previous implementation.

Subsequent startup diagnosis found the same stall in the user's own PowerShell
launches: both application processes had zero CPU use, one thread in the
`Initialized` state and no startup banner. `main` prints that banner before Bevy
initialization. AVG's `aswhook.dll` was loaded in both Cargo parents, and
`C:\ProgramData\AVG\Antivirus\log\autosandbox.log` explicitly recorded
`target\debug\ech_app.exe` and the application/simulation test binaries with
`Result: Sandboxing` and `Instrumentation inside sandbox requested`. Its last
diagnostic-executable entry had no result. This makes AVG startup interception
the leading explanation; a retry after resolving that interception is still
needed to confirm the cause. No antivirus setting was changed. There is no
evidence here that a presentation system or simulation command has started.

Cleanup reduced new artifact candidates from **2,425 files / 13.15 GB** to
**eight files / 9.70 MB**. All 237 already tracked artifact files were preserved.
Full generated runs remain local in
`target/evidence-archive/presentation-captures-2026-10-03/`; new capture folders
are ignored by default. The [review set](../artifacts/counter-presentation-review/README.md)
contains four lossless screenshots, two small labelled previews and concise
results. Its successful recordings predate this grouping follow-up.

Follow-up source changes: `crates/ech_app/src/toolbar.rs`,
`toolbar_icon_tests.rs`, `toolbar_grouping_tests.rs`, `command_cards.rs`,
`hierarchy_input.rs`, and `command_input_probe.rs`; plus
`crates/ech_sim/src/state/command_hierarchy.rs`, which only exposes the unchanged
read-only admission predicate. Documentation/cleanup changes are `.gitignore`,
this report, `docs/architecture.md`, `docs/force-presentation-v1.md`,
`docs/inspector-macro-totals-v1.md` and the eight-file review set. No simulation
rule, scenario, map, command transaction or dependency changed.

The normal-scenario native probe now supports
`ECH_COMMAND_INPUT_NORMAL_SOURCES=1` without reconstructing scenario forces or
removing their startup operations. It uses independent Regiment/Brigade/Division
sources and stays paused. Per-frame clip capture now requires the explicit
`ECH_COMMAND_INPUT_CLIPS=1` flag. Capture output belongs under `target/`.

## Control contract audit

The audit read the working tree, the pinned Bevy 0.19.0 dependency, architecture,
force-presentation and counter-readability documents, selection and hierarchy
tests, Git history, and source snapshots in `target/counter-ui-baseline`,
`target/readability-before`, `target/inspector-before` and
`target/force-presentation-baseline`. Older reports were starting points.
The task's starting source and executable are preserved separately under
`target/command-input-baseline`.

| Input | Recovered historical contract | Compatibility behavior |
| --- | --- | --- |
| Plain left: Battalion | Select physical UnitId | Inspect/select physical singleton |
| Plain left: HQ | Git `0b33c87` also selected represented FormationId; the later inspector-first snapshot selected only the physical HQ | Inspect/select physical HQ |
| Plain right | Contextual terrain movement/advance/attack | Existing physical-unit order path |
| Ctrl + left: HQ | Git `0b33c87` toggled an independently commandable formation | Toggle the physical HQ UnitId; explicit hierarchy actions resolve its represented FormationId |
| Ctrl + left: other physical unit | No uniform historical contract; several adapters ignored Ctrl | Toggle that UnitId once on completed click, as explicitly requested in this task |
| Ctrl + left: formation OOB row | Capability-validated formation toggle | Preserve canonical FormationId toggle |
| Ctrl + left: local/group counter | No historical whole-roster command contract | Browse exact local members; choose explicit members without selecting distant subordinates |
| Ctrl + right | No hierarchy handler found in available Git history or source snapshots; historical right-button code used the geographic order path | Hierarchy-intended gestures must not emit movement; attachment contract remains unrecovered |
| Shift + left | Terrain/tray toggled; counter Battalion added; counter HQ replaced; OOB/inspector ignored Shift | Preserve these surface-specific behaviors. Expanded counter rows match ordinary counters. Ctrl takes priority when both modifiers are held |
| Shift + right | Append movement/advance waypoint | Preserved |
| HQ double-click | Older terrain handler selected effective descendant UnitIds; the accepted force-presentation path selects the represented formation | Completed unmodified double-click follows canonical whole-formation selection |
| Formation summary double-click | Added by force-presentation milestone | Unmodified double-click selects whole formation; single-click browses local presence |
| Box selection | Drag on terrain; Shift adds | Preserved; cancelled gestures issue no commands |
| Camera | Middle-button pan and existing keyboard/wheel controls | Preserved; camera gestures cancel pending counter clicks |
| Create Corps / Form Army | Explicit toolbar operations through existing GameCommands | Same authoritative commands; explicit selected HQs and formations resolve through one app adapter |
| Attachment to an existing HQ | No runtime attachment command or Ctrl-right binding recovered | Requires clarification; do not invent a new hierarchy mechanic and call it restored |

Selected-Corps-frontline Ctrl-HQ assignment is a separate existing shortcut.
It retains first refusal so its accepted action is not followed by ordinary
counter selection on release.

## Reproduced causes

- Tactical singleton, OOB unit and inspector member adapters discarded Ctrl.
  Ordinary inspection could replace the physical selection even when the user
  intended to add another HQ.
- Counter click history contained target and time, but no modifiers. Two
  modified clicks could promote to an unmodified formation double-click.
- OOB and inspector selection occurred on press, without stable semantic target
  validation at release.
- Create Corps filtered incompatible raw sources before command submission.
  The UI could silently turn a mixed selection into a smaller eligible subset.
  Core command admission already validates every submitted source; no core
  defect was established.
- All HQ labels received a 104 × 36 logical-pixel face. Common labels did not
  need that width.
- Shared rows of height 34–36 pixels were compressed into offsets of ±27
  pixels. The resulting faces covered each other. A second cache layout pass
  also grouped only by coordinate, omitting faction.
- Residual overlap access existed only in the inspector after an initial
  counter click. There was no routine on-map member access control.
- The new on-map `+` exposed an input-priority conflict in the V3 Adequate
  scene: its button received the press, but frontline picking also selected
  the line underneath. The resulting world capture cancelled the access
  release. Recorded dispatch traces confirmed the button target, camera and
  focus were stable. Dedicated access surfaces now block underlying frontline
  input; ordinary frontline picking also respects shared UI capture.
  The failed `diagnostic-v3/native.log` trace remains in the local raw archive
  described in the [evidence index](../artifacts/counter-presentation-review/README.md).
- The new access layer initially dirtied unchanged Node/Text fields every frame,
  including hidden rows. Equality guards now preserve Bevy's change detection;
  idle production-project tests verify zero unnecessary component changes.

## Scope and boundaries

Selection uses stable UnitIds and FormationIds. Local presence, screen overlap
and actual shared occupancy retain separate identities. Physical HQ selection
does not turn a move into formation relocation. Hierarchy actions resolve
selected physical HQs only when explicitly invoked and revalidate every source
through the existing authoritative transaction.

No production scenario force, map asset, movement rule, hierarchy rule, AI,
simulation cadence, dependency version or public branding is changed. Native
verification fixtures, where used, are opt-in independent authoritative states.
No commit is made.

## Selection and command path

Counter, OOB and inspector adapters retain the semantic target from press to
release. A completed physical click calls `SelectionContext::select_physical_unit`
with Replace, Add or Toggle. Ctrl toggles one stable UnitId; opening the inspector,
changing its page or opening the access list does not clear other selected units.
Explicit formation rows use the existing capability-validated FormationId path.
An unmodified HQ double-click promotes to its represented formation through that
canonical path. A summary double-click selects its whole formation explicitly;
single-click browsing retains the local presence scope.

Click history includes modifiers. A modified repeat cannot promote to an
unmodified double-click. Changed targets, dragging, lost focus, Escape and camera
motion cancel pending gestures. Camera cancellation includes projection,
transform, viewport and UI/display scale changes. The selection summary above
the inspector distinguishes physical units/HQs from explicitly selected
formations.

Create Corps and Form Army share `hierarchy_input::resolve_sources` with toolbar
availability and feedback. The adapter captures explicit UnitIds and
FormationIds, resolves physical HQs only for this hierarchy action, deduplicates
sources and rejects incompatible physical Battalions or formations. Ancestor
normalization is used for eligibility, while the queued command retains all
explicit deduplicated sources for authoritative admission to validate again.
The existing `GameCommand::CreateCorps` / `GameCommand::FormArmy` transactions
retain authority, administrative parents, command eligibility and physical-HQ
placement/lifecycle rules. The UI does not manufacture formations or HQs.

Ctrl-right is intercepted before contextual terrain orders, including counter
and drawing-tool routes. It leaves the selected sources intact and reports the
unavailable binding with the existing toolbar alternatives. No destination
attachment transaction or pending attachment chooser is implemented: the
historical operation and corresponding authoritative command were not recovered.

## Counter layout and access

- Common HQ faces are **80 x 32 logical pixels**, down from 104 x 36. The longer
  ARMY GP label receives 96 pixels. Level labels retain 13-pixel text. Shared
  metrics determine artwork, label room, layout, culling, hover and picking.
- Real co-occupancy is keyed by faction and occupied microhex. A singleton face
  remains centred on its terrain-surface anchor. A shared block has one compact
  HQ row and at most two combat rows, each 20 pixels high with 2-pixel gaps: a
  maximum 64-pixel block centred on that same anchor.
- Multiple HQs have an explicit multiplicity row. Combat profile/activity rows
  form an exclusive partition; overflow remains visible and accessible. HQs
  never acquire combat-battalion readiness meters or contribute to BN totals.
- A persistent `+` beside a shared block opens a retained, six-row paged access
  list. Individual HQs and Battalions retain their own IDs and support the same
  completed modifier gestures. Full details stay in the fixed inspector.
- A residual screen overlap offers an on-map `+` on hover. Its list identifies
  separate counters and locations before member selection. Nearby microhexes,
  physically co-located HQs, and formation presences remain distinct targets.
  The inspector Overlaps action remains available.
- Camera motion projects cached memberships and checks the published rectangles
  for the active hover target. It does not rebuild hierarchy or solve all pairs
  of counter collisions. Membership rows refresh on relevant cache changes or
  navigation, not on every camera frame.

## Original milestone verification

Final verification results and evidence are recorded below. Desktop computer-use
discovery failed with native pipe error 2. Native recordings use framework
ButtonInput and window cursor events through production dispatch; they are not
manual OS gestures.

### Commands and results

| Command | Final result |
| --- | --- |
| `cargo fmt --all -- --check` | Passed |
| `rustfmt --edition 2024 --check` with all 30 `include!` source files | Passed; exact file arguments in the result log |
| `cargo check --workspace --all-targets` | Passed |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Passed |
| `cargo test --workspace --all-targets` | 1,244 passed, 0 failed, 3 existing ignored |
| `cargo test -p ech_app macro -- --nocapture` | 30 passed |
| `cargo test -p ech_app overview -- --nocapture` | 22 passed |
| `cargo build -p ech_app` | Passed |
| `git diff --check` | Passed; existing CRLF normalization notices only |

Exact commands, exit codes, durations, native-route results and retained image
hashes are consolidated in [results.json](../artifacts/counter-presentation-review/results.json).
Workspace passes comprise 555 app, 70 core, 2 mapgen and 617 simulation tests.
The three ignored tests are pre-existing external-V3-package tests. Focused
checks also passed for hierarchy (9), access (4), the combined terrain/OOB/
inspector workflow (1), Shift compatibility (1), and the frontline filter (90).

All five native routes passed with the same final executable: clean and
shared-stack command fixtures, V2, standard V3 and V3 Adequate. All three force
routes passed the rendered on-map overlap sequence. Full logs, exact-frame CSVs,
original manifests and the final link/source audit remain in the ignored local
archive described by the [evidence index](../artifacts/counter-presentation-review/README.md).
No `ech_mapgen` executable was run because this milestone does not generate maps.

### Visual evidence

| Evidence | Files |
| --- | --- |
| Matching 3-HQ / 1-Battalion fixture | [Before](../artifacts/counter-presentation-review/before-shared.png), [compact block](../artifacts/counter-presentation-review/after-shared.png), [individual members](../artifacts/counter-presentation-review/shared-members.png) |
| Ctrl selection and explicit Corps/Army commands | [Shared-stack checkpoint preview](../artifacts/counter-presentation-review/command-workflow.gif) |
| Paused three-level zoom | [V2 preview](../artifacts/counter-presentation-review/paused-zoom.gif) |
| Dense V2: distinct screen-overlapping presences | [Separate-counter list](../artifacts/counter-presentation-review/separate-presences.png) |
| All five native routes and reconciliation | [Compact results](../artifacts/counter-presentation-review/results.json) |

The curated set contains eight files totaling less than 10 MB. Full recordings,
other final and intermediate images, detailed traces and CSVs remain in the
local archive. The four PNGs are losslessly optimized with identical decoded
RGB pixels. Small GIFs are explicitly labelled previews: the workflow shows
18 recorded checkpoints; the zoom retains 26 sampled frames. They do not replace
the complete archived recordings. The native
force routes additionally check full-face singleton clicks at spawn, HQ and
summary double-click, inspector overlap access, pan/resize alignment, terrain
only, unchanged paused GameState and all three active mode labels. Each route
reconciles exact UnitId sets for 1,062 frames of the 1,064-frame run. The final
44 frames additionally exercise the on-map overlap browser; the original
1,020-frame zoom sequence is retained for the timing comparison.

### Exact workflow assertions

The opt-in clean and shared-stack command routes both completed 24 checkpoints.
They use actual laid-out counter, access-list, toolbar and clock button centres;
press, hold and release events go through the normal input systems. They never
assign selection, commands or button Interaction values directly.

| Operation | Asserted result |
| --- | --- |
| Select HQ 1090, Ctrl-add 1190, Ctrl-add 1490 | Physical sets `{1090}`, `{1090,1190}`, `{1090,1190,1490}`; no implicit FormationIds |
| Ctrl-remove 1190, then re-add it | `{1090,1490}`, then `{1090,1190,1490}`; one toggle per completed gesture |
| Repeated view changes and resize | Seven checkpoints retain the exact three UnitIds, empty FormationSelection, paused GameState and empty command queue across Tactical, Formations, Macro and UI scale 1.25 |
| Create Corps | Formation 20049 has exactly children 110, 112 and 130; HQ 2591 is created once; original units and administrative parents are preserved |
| Select that Corps HQ and Brigade HQ 1290 | Create Corps rejects the incompatible Corps source; Form Army succeeds through the existing transaction |
| Form Army | Army 20050 preserves Corps 20049, its HQ and children; one missing Corps is created for formation 115, with exactly the required new Army/Corps HQs |
| Select HQ 1090 and Ctrl-add Battalion 1001 | Both hierarchy actions reject the incompatible mixture without silently dropping the Battalion or changing state/queue |
| Ctrl-right on new Army HQ 2592 | Source selection `{1490}` survives; exact GameState and empty queue prove no movement/attack or hierarchy command was emitted |
| Resume, wait, Pause | Both final routes advance 34 real simulation ticks; exact unit/HQ identities, hierarchy and logical selection survive, with no movement or destination orders |

Physical totals change from 78 units / 10 HQs to 79 / 11 after Create Corps and
81 / 13 after Form Army. These are intended authoritative command results.
Selection and navigation stages instead assert unchanged authoritative state.
Every command checkpoint reconciles exact cached, published and off-screen
UnitId sets, not just widget counts.

Hierarchy-adapter and retained-toolbar tests also cover raw-source deduplication, actor restrictions,
mixed factions, unknown/non-independent sources, Battalion mixtures, admission
after effective-assignment expiry, and rejection after operational state changes.
They apply queued commands through the production command boundary and verify
OOB/cache refresh. Existing authoritative ancestor normalization and
administrative/operational cycle tests remain in the workspace suite.

Shared-occupancy fixtures cover 1 HQ + 1 Battalion, 1 HQ + 3 Battalions with
Holding/Moving/Attacking groups and overflow, 2 HQs + 2 Battalions, and
3 HQs + 1 Battalion, for both factions. Tests assert exact exclusive membership,
stable order, bounded layout, idle caches, UI/display scales and unchanged
simulation. Separate overlap tests retain distinct neighbouring microhex and
split-presence keys even at identical screen rectangles.

The combined headless map/OOB/inspector test selects HQ 1090 on terrain, adds
1190 through the OOB and 1490 through the inspector, then removes/re-adds through
different surfaces. Each press is selection-neutral; every release checks the
exact roster, empty FormationSelection, unchanged GameState and empty queue.
Its terrain hit is supplied and inspector Interaction is assigned by the test;
this verifies the real adapters, not OS or rendered UI hit testing.

Opening an access group also follows canonical inspection context. A production
access-input test covers Open/Group with Move and Attack armed: release clears
the armed tool while preserving physical `{1090,1190}`, formation `{130}` and
authoritative state. This fixes a review finding where browsing could hide the
toolbar while leaving its previous tool active.

The access layout test also runs repeated open and closed idle frames and asserts
zero changed Node, Text or button-enabled components. Moving projected geometry
changes only the marker and occupied-anchor nodes, with zero additional member
source visits. Hidden markers remain retained and settle without further writes.

Input-priority regressions place a real frontline below the access control.
Open, separate-group browsing and Ctrl member toggles preserve source selection
and emit no hidden frontline command. A separate exposed physical-HQ control
still emits the established Ctrl-HQ participation command. Ordinary shared UI
surfaces block idle frontline picking. Active Create/Edit line authoring retains
its existing priority over decorative counter surfaces; dedicated access controls
and panels still block world authoring.

The added V2 native overlap sequence opens the on-map `+` at formation 111's
local presence, chooses formation 113's separate presence and displays exactly
UnitIds `{1005,1006}`. The existing explicit formation selection `{143}` remains
unchanged, physical selection stays empty, and closing the browser emits no
command. This exercises screen overlap without turning the two presences into
a shared physical stack or selecting the target formation's distant members.

### Presentation cost

The comparison uses matching V2 frame IDs and active modes in the preserved
starting executable and the final executable. Capture frames plus/minus five
frames and mode-transition settling are excluded from both samples. Values are
debug-build main-world schedule time, in milliseconds, including input dispatch
and probe/diagnostic work.

| Held view | Frames | Before median / p95 | Final median / p95 |
| --- | ---: | ---: | ---: |
| Tactical | 48 | 23.693 / 25.167 | 26.817 / 30.105 |
| Formations | 9 | 26.034 / 26.381 | 29.837 / 35.356 |
| Macro | 65 | 27.584 / 29.799 | 31.750 / 37.175 |
| Resized Tactical, UI scale 1.25 | 15 | 23.318 / 23.934 | 23.528 / 26.196 |

The final runs show added schedule cost, not a speedup. Access layout medians
range from 0.356 to 0.425 ms across the measured stages. Input dispatch is
included in schedule timing and was not timed independently. These are single
runs with ordinary runtime variance, not GPU timings or a statistical claim.

Camera-only access membership visits were **zero across 666 measured frames**;
tactical source visits after startup were also zero. All 78 physical units remain
in the simulation throughout the paused comparison. Changing counter count does
not reduce simulation entity count. The [compact results](../artifacts/counter-presentation-review/results.json) retain the comparison and cache-work
summary. Exact sample frames, projection timings and per-route CSVs remain in
the local raw archive.

### Remaining checks and incomplete contract

- **Ctrl-right attachment is not restored.** No matching handler or runtime
  attach-to-existing-HQ command was found in the available history. The guard
  and actionable feedback are implemented. Recovering the source revision or
  exact established operation is required before adding its canonical intent
  and pending multi-HQ destination chooser. The local member chooser does not
  claim to be that hierarchy destination workflow.
- Cycle rejection is covered by existing authoritative tests, not by an
  unavailable UI attachment command. Native enemy-authority, HQ-capacity
  exhaustion, stale-HQ removal and different-Force-root command sequences were
  not recorded. Helper/core tests cover actor restrictions, roster validation,
  ancestor normalization and cycles. HQ-placement-capacity exhaustion, stale
  selected-HQ removal and different-Force-root hierarchy rejection were not
  specifically verified in this milestone.
- Manual OS pointer, focus-loss and camera gestures remain unperformed because
  desktop automation discovery failed. Cancellation and modifier behavior have
  deterministic input tests. Native access paging/drag still needs a manual
  pass. The native stack list, on-map separate-presence browser and inspector
  overlap fallback were exercised; distinct overlap keys are regression-tested.
- The exact user scenario was not identified. Unmodified Northern Italy V2,
  standard V3 and the existing V3 Adequate defence scene are captured. Focused shared-stack
  screenshots use explicit opt-in fixtures, not changed production forces.
- Dense Formations views still contain overlapping faces. The inspected final
  images show the on-map chooser exposing separate locations and exact local
  members. This milestone does not add global counter packing.
- This input milestone did not implement formation relocation. The subsequent
  [Formation Relocation and Deployment v1](formation-relocation-v1.md) adds that
  separate authoritative command without changing these gestures.

## Build and reproduction

Run the existing scenes from the repository root:

```powershell
cargo run -p ech_app -- --scenario=italy
cargo run -p ech_app -- --scenario=italy-v3
cargo run -p ech_app -- --scenario=italy-v3-defence-adequate
```

The V3 route uses the existing local terrain package. No map generation is
needed. Select physical HQs with plain/Ctrl-left clicks, then use Create Corps
or Form Army in the command panel. Use a shared block's `+` for individual
members; unmodified HQ double-click explicitly selects its formation.

Opt-in evidence routes write generated files under ignored `target` paths:

```powershell
cargo build -p ech_app
$env:ECH_COMMAND_INPUT_CAPTURE = 'target/presentation-captures/stack'
$env:ECH_COMMAND_INPUT_FIXTURE = 'stack'
& .\target\debug\ech_app.exe --scenario=italy
Remove-Item Env:ECH_COMMAND_INPUT_CAPTURE, Env:ECH_COMMAND_INPUT_FIXTURE
$env:ECH_FORCE_PRESENTATION_CAPTURE = 'target/presentation-captures/v2'
& .\target\debug\ech_app.exe --scenario=italy
Remove-Item Env:ECH_FORCE_PRESENTATION_CAPTURE
```

The original runner and analysis scripts remain with the archived raw runs.
`ECH_COMMAND_INPUT_FIXTURE=clean` reconstructs an isolated command-admission
fixture without the scenario's pre-existing operations. `stack` additionally
places existing HQs 1090, 1190 and 1490 with Battalion 1001 in microhex (-7,-2).
The baseline shared-stack capture uses the preserved old renderer with the same
fixture. These environment variables are absent during ordinary play.

## Original milestone changed files and preserved work

The repository already contained uncommitted presentation work. The following
25 source/document files differ from the preserved task-start tree; this is not
the broader Git diff against HEAD. The original `starting-status.txt` and
`source-inventory.json` remain in the local archive under
`target/evidence-archive/presentation-captures-2026-10-03/command-input-compatibility-v1/`.

All source paths below are relative to `crates/ech_app/src/`:

| Files | Change |
| --- | --- |
| `selection.rs` | Shared completed gestures/modifiers, physical selection adapter, cancellation and Ctrl-right guard |
| `oob_panel.rs`, `oob_panel/tests.rs` | Completed OOB clicks and exact cross-surface selection tests |
| `operational_ui.rs`, `operational_ui/local_inspector.rs`, `operational_ui/unit_inspector.rs` | Inspector adapters, persistent selection summary and test registration |
| `formation_overview_ui.rs`, `macro_overview_ui.rs` | Consistent completed selection/browsing and published overlap access |
| `counter_style.rs` | Central compact dimensions and shared artwork/text metrics |
| `units/micro_stacks.rs` | Coordinated faction/microhex blocks, explicit overflow and stable access labels |
| `counter_access.rs` | Retained on-map access lists, separate overlap targets and input tests |
| `frontline.rs` | Access/UI priority for frontline picking, preserved modal authoring and Ctrl-HQ shortcut, regression tests |
| `hierarchy_input.rs` | Explicit source snapshot, validation and canonical command intents |
| `toolbar.rs`, `hierarchy_toolbar_tests.rs` | Shared hierarchy command path, feedback and admission workflow tests |
| `simulation.rs`, `clock.rs` | App-only authority query and access to the existing production command boundary for tests |
| `main.rs`, `counter_ui_probe.rs` | Access plugin and opt-in probe registration |
| `command_input_probe.rs`, `force_presentation_probe.rs` | Native workflow, membership and timing evidence |

Documentation changes: `docs/architecture.md`, `docs/counter-readability-v1.md`,
`docs/force-presentation-v1.md` and this report. Review evidence is curated in
`artifacts/counter-presentation-review/`. Raw captures, scripts and logs are
preserved locally under `target/evidence-archive/presentation-captures-2026-10-03/`.
Within that archive, `verified-*` denotes the corrected runtime; other run
prefixes are intermediate evidence. Generated captures are ignored by default.
No authoritative crate, production map/scenario asset or dependency changed.
Unrelated dirty files remain preserved; no commit was created.
