# Bevy UI readiness

Status: compatibility bridge implemented. Input, accessibility, transformed
clipping and physical-pixel readout regressions passed, as did the final optimized
V3 overview renderer probe. See the [migration report](bevy-0.20-migration.md)
for the complete acceptance scope and remaining limitations. No HUD redesign was
performed. Manual OS gestures and native manual focus checks remain **UNVERIFIED**.

## Existing integration

Project Echelon uses handwritten retained Bevy UI in `ech_app`: `Node`, `Text`,
legacy `Button`/`Interaction`, and shared `OperationalUiTheme`. It uses no egui,
Feathers, BSN, or third-party picking framework. `hud.rs` owns the dock, tabs,
occupied panel rectangles, visibility, and preferences; `ui_theme.rs` owns scaling,
keyboard traversal and press-origin capture. The current player interface is
described in [Player HUD v1](player-hud-v1.md).

Retain the existing caches and bounded entity pools:

- `oob_panel.rs` keeps twelve row slots and caches structural catalogues and
  summaries; `oob_panel/model.rs` supplies stable logical keys and visible rows.
- `combat/inspector.rs` caches real `CombatDetailView` data and retains nine row
  slots per side, with paging and visibility-aware stable-ID selection.
- `operational_ui.rs` and its unit/local inspectors cache derived summaries;
  local membership uses bounded three-row pages.
- Counter access, force summaries and map overlays retain their existing
  revision-based caches. Camera motion must not rebuild simulation summaries.

All authority remains in pure-Rust `ech_sim`/`ech_core`. Widget actions reuse
client-local selection and the existing queued `GameCommand` pathway. UI entities
must never become saved unit, formation, combat or command identity.

## Implemented migration boundary

`ui_button.rs` defines one narrowly documented `UiInteraction` type alias to the
released legacy interaction component, with a deprecation allowance only on
that alias. A project-owned `UiButton` marker retains `Node`, that interaction
alias, and `FocusPolicy::Block`. Consumers import these as
`Interaction` and `Button`, preserving handler and constructor spelling. No new
widget, picking or input-focus dependency feature was added for this bridge.

The released engine still updates this interaction component through
`ui_focus_system`. Its legacy button alias exposes a private underlying marker,
so a downstream button type alias is insufficient. The project marker reproduces
its required components without changing the interaction component's identity,
adding observers, or introducing a new picking/focus stack. This is a temporary
compatibility boundary, not adoption of modern headless widgets. See the tagged
[legacy interaction source](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui/src/focus.rs)
and [legacy button source](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui/src/widget/button.rs).

Native accessibility also queries the private legacy marker. `UiButton` therefore
requires an `AccessibilityNode` with Button role so Bevy can publish bounds and
transforms on the first frame. Its small accessibility plugin restores the native
role and last text-child label after the engine's accessibility phase, including
image-backed buttons that otherwise become Image role. It reacts only to changed
button/image markers, preserves other attributes and existing actions, and adds
no actions. The explicit `accesskit` pin matches the existing locked dependency;
it is needed because Bevy does not re-export its role enum. See the tagged
[native accessibility behavior](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui/src/accessibility.rs).

Three added regressions in `ui_theme_input_tests.rs` exercise required components
and explicit overrides, the real released focus backend's left-only
pointer-down/held/released behavior, and single Enter/Space activation with
consumed Escape. Camera association uses Bevy's actual propagation; layout bounds
are supplied without a renderer. These and the existing capture/focus tests
passed in the migrated workspace test run. Strict UI, camera, command-boundary
and mesh-publication ordering is unchanged by this bridge. Three tests in
`ui_button.rs` additionally cover initial accessibility presence, last-child/span
labels, image-role phase
ordering, attribute preservation, stale-label clearing and unchanged-frame work;
all three passed. The image-role ordering test supplies the private engine phase's
role/bounds effect; it does not claim a native assistive-technology session.

`ui_clipping.rs` uses the released renderer's polygon clipper for complete
transformed ancestor stacks. Pointer tests remain exact in physical pixels;
keyboard traversal requires a positive-area joint intersection. Probe-only
full-visibility checks retain the previous half-physical-pixel allowance. Six
geometry tests and four additional input/probe integration tests passed, covering
rotation, scaling, disjoint clips, thin intersections, `FullyClipped`, stale focus
and full-corner visibility. Existing axis-aligned clipping tests also passed.

The selected terrain-readout fit diagnostic in `selection.rs` now consumes
`TextLayoutInfo.size` directly. Bevy 0.20 reports that size in physical pixels,
where 0.19's UI system normalized it to logical units. Multiplying by the target
scale again double-counted DPI. Only this diagnostic conversion and its comment
changed: fit threshold, padding, fonts and HUD layout remain intact. A regression
uses the actual assertion with physical text bounds and `scale_factor = 1.5`;
it passed in the final workspace test run. The final optimized V3 probe also
passed: physical text `(511, 504)` plus padding `(24, 24)` fits panel `(568, 528)`.
See the tagged
[UI text system](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui/src/widget/text.rs)
and [text layout units](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_text/src/pipeline.rs).

The recorded UI results above come from
`cargo test --workspace --all-targets --locked --offline` in
`logs/final-test.log` under this task's isolated evidence root. Headless ECS
tests prove the specified engine-focus/component and injected-input behavior.
Native renderer probes exercise rendered startup and production framework
handlers, with their exact pass/fail scope in the migration report. Neither
establishes physical mouse/keyboard gestures, real desktop focus transitions,
screen-reader operation or manual nested-popup behavior. Those checks remain
**UNVERIFIED**; no automatic probe is described as manual input evidence.

The optimized V3 run in `native/migrated/overview-v3-final` verified visible
geographic labels, bounded local inspection with hidden raw diagnostics, Lago di
Garda, automatic close/macro/close transitions, unchanged authoritative state and
an empty command queue. Recorded PNG review covers dense overview, named lake,
unit HUD and formation HUD views.

The separate inspector pointer fixture remains unresolved: both
`native/baseline/verified-inspector` and `native/migrated/verified-inspector`
failed the same assertion, selecting `None` where `Some(UnitId(1090))` was
expected. These runs do not establish native HQ picking parity; passing headless
selection tests and rendered captures do not replace that missing evidence.

## Subsequent screen modernization

Custom-styled `bevy_ui_widgets` is suitable for player controls: its headless
widgets leave visuals and most state updates to the application. Reuse the
existing theme and cached facts. Feathers is appropriate for Developer panes
and prototypes; its design targets editor tooling. Neither should replace the
HUD during the engine migration. See the tagged
[widget architecture](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui_widgets/src/lib.rs)
and [Feathers scope](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_feathers/src/lib.rs).

Headless button adoption requires an explicit input integration milestone.
Default buttons activate on release; `ActivateOnPress` changes pointer timing,
and pointer handlers do not restrict activation to the left mouse button.
The UI picking backend also ignores `FocusPolicy` and normally treats unmarked
nodes as blockers. Adding it without adapting decoration, empty roots, focus
and existing gesture handlers risks duplicate or unintended actions. See the
tagged [button implementation](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui_widgets/src/button.rs)
and [UI picking implementation](https://github.com/bevyengine/bevy/blob/v0.20.0/crates/bevy_ui/src/picking_backend.rs).

Reusable helpers should cover panel shells, controlled tabs, admitted action
buttons with disabled reasons, retained list row pools, and popup placement and
focus restoration. Preserve these contracts:

- General buttons dispatch once on left pointer-down; selection rows validate
  semantic targets and modifiers on completed release.
- Tab/Shift+Tab visits visible enabled controls. Enter/Space activates once;
  focused Space does not also pause the simulation. Escape releases UI focus
  and consumes that frame before map shortcuts.
- UI-origin drags retain capture through release outside or closure of a panel.
  UI scrolling blocks map zoom. Hidden, fully clipped and empty roots do not
  capture input. Text-entry and nested popups need explicit focus ownership and
  innermost-first Escape handling.
- Drawing and hit testing share `HudLayout`, physical clipping and
  `UiScaleContext`; popups clamp to the usable viewport and respect dock/layer
  placement. Switching panels never selects units, centres the camera or orders
  formations implicitly.

Large hierarchy lists should retain the twelve-slot OOB viewport model, or use a
fixed viewport row pool with small overscan. Cache expansion/filter results by
stable domain keys; update visible rows on relevant revisions, not by rebuilding
one entity subtree per formation every frame. Retained engine rendering does not
eliminate application text or layout work.

Modernize the **Battle pane** first, retaining its standalone placement fallback.
It has a contained real-data surface: stable `CombatId`, factual participants,
Strength/Organisation, pin/close/centre, bounded paging and existing selection
adapters. Preserve command admission, result retention and faction visibility;
introduce no inferred losses, victory probabilities or new combat mechanics.

The [official 0.19-to-0.20 guide](https://bevy.org/learn/migration-guides/0-19-to-0-20/)
and [released widget documentation](https://docs.rs/bevy_ui_widgets/0.20.0/bevy_ui_widgets/)
are the migration references. Use tagged release source when documentation is
unavailable, rather than unreleased main-branch APIs.
