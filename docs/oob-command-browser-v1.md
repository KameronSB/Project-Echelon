# Project Echelon: OOB Command Browser V1

See [the V3 command guide](command-interface-oob-v3.md) for the current four views, keyboard shortcuts and battalion controls. This document records the original single-tree browser.

Implemented on `feat/oob-command-browser-v1`, preserving the uncommitted First Playable Battle baseline. No reset, merge, commit, simulation-mechanic change or dependency upgrade was performed.

## Checkout audit and reuse

- `Cargo.toml` still pins Bevy `=0.19.0`; the lock retains `bevy_ui`/`bevy_ui_render` 0.19.0 and existing ECS/text/render subcrates 0.19.1. This is retained native Bevy UI, with no egui or additional framework.
- The old `oob_panel.rs` flattened formations into one two-line text block, with manual scrolling and hit regions. Its stable selection and effective-command semantics are retained in a structured browser, replacing the text block.
- `ech_sim::OrderOfBattle` supplies `FormationId`, `UnitId`, `effective_parent`, `administrative_parent`, `command_node_formation`, physical HQ mappings and capability validation. No absent echelon or HQ is invented. `docs/independent-startup.md` describes the actual 100-formation, 78-unit startup: ten independent roots, 68 battalions and ten physical HQs, without precreated Army/Corps/Force.
- `readiness.rs::derive_readiness` already deduplicates stable UnitIds, excludes HQs from combat condition, excludes defeated units from condition denominators, and weights Organisation by maximum personnel strength. Its existing unequal-weight tests remain in the complete suite.
- `GameState::operational_unit_diagnostic` reads retained authority/commitments without running planners. The browser reuses its availability, manual/protected and operational-reserve classification. Critical frontage warnings come from the existing `operational_summary`; holding alone is never an attention warning.
- `FormationSelection`, `MapSelection`, `InspectorState`, the existing formation toolbar, `CameraFocusRequest`, battle participant selection and `UiInputCapture` remain the integration points. Commands still use their existing validated paths. The browser itself never writes a `GameCommand`.

The sandbox has no fixed active-player resource and permits commands for both factions. The browser therefore explicitly starts in **Side A — command tree**, offers Side B, and labels all-side browsing **DEBUG**. This is a viewing scope, not new command authority or fog of war. Effective command parentage drives the tree; administrative parentage and operational attachments remain visible in the selected formation's existing inspector.

## Presentation and interaction

The browser has an opaque header, separate scope/search/filter controls, aligned disclosure/echelon/name/count columns, selected row surfaces, hover surfaces and a separate keyboard-focus outline. Names and controls use bundled Noto Sans; its source, checksum and redistribution license are recorded in [assets/fonts/README.md](../assets/fonts/README.md). It does not use an OS-installed font. No icon assets were added.

Width adjusts from 340 to 380 logical pixels with the header's minus/plus controls and clamps to the viewport. Height uses the available space above the existing 330-pixel inspector, with a 700-pixel maximum. Header/filter and footer actions stay fixed while the list pages. Twelve row slots are retained; only the viewport slice is shown. Long names preserve a distinguishing suffix when shortened and appear in full on hover or in selected details. Battalion rows show their type/activity rather than repeating formation statistics.

Physical HQ rows occur exactly once under their real owner. A formation using a shared command host refers to that existing HQ for Locate; it does not get a duplicate row or entity. Forces and unspecified groups are not labelled as physical HQs.

Search matches full formation names and map/battle unit designations such as A-01, case-insensitively. Battalion rows include those designations so map, battle and browser identity agree. **All / In combat / Needs attention** use factual current states. Matches retain their ancestor path; contextual ancestors are labelled explicitly. Search/filter disclosure is temporary, while ordinary tree expansion survives query changes and simulation updates. Explicit chevron collapse still works inside a filtered view. Empty results are explicit.

Selection from map/battle rows opens its ancestry and scrolls to it once when its stable identity or hierarchy changes. Ordinary statistics updates do not keep pulling the viewport back. If the scope/query/filter hides selection, **Selection hidden — click to reveal** offers an explicit reset of the query/filter and scope; there is no silent change. Removed references are pruned from client selection. Reassignments rebuild the actual command path while retaining stable unit identity.

### Exact controls

1. Run `cargo run -p ech_app`, or enable the existing local battle with `$env:ECH_BATTLE_DEMO='1'` before launch. The latter opens paused; the OOB and battle inspector can remain open together.
2. Click the scope button to cycle Side A, Side B, All sides (debug). Minus/plus changes browser width. **Hide** or `O` hides the panel; `O` reopens it.
3. Click **Search names…** and type. Backspace removes the last character; Ctrl+Backspace clears. Search input consumes shortcuts, including `O`, time keys and map commands.
4. Click a chevron to expand/collapse only. Click a formation row to inspect that formation and activate its existing command toolbar; this does not select or issue manual orders to every subordinate. Ctrl-click retains existing capability-validated formation multi-selection. Click a battalion/HQ row to select that real unit and its map location.
5. With the tree focused, Up/Down moves keyboard focus through visible rows, Right expands/enters a visible child, Left collapses/goes to parent, and Enter selects. Tab switches between search and tree; Escape releases keyboard focus. Focus and selection are separate. Existing time/map shortcuts resume after focus is released.
6. Wheel-scroll anywhere inside the OOB, or use footer previous/next page controls. Scroll is consumed even at list boundaries. Pointer presses originating inside the panel remain captured through release; empty map space outside remains usable.
7. **Locate HQ** resolves the selected formation's authoritative on-map HQ/command host. **Centre unit** uses the selected unit. Browsing alone never moves the camera. Unavailable targets are disabled with an explanatory tooltip.
8. Scroll the existing lower-left inspector for the full command chain, administrative relationship, condition policy, activity and commitments. The existing bottom formation toolbar and its order-navigation actions remain unchanged.

## Aggregation policy and performance boundary

Roster counts refer to the **full effective command subtree**, never just matching search results. Membership is a unique UnitId set; HQs are separate and never counted as combat battalions. The roster includes existing defeated battalion records, while condition percentages explicitly use surviving battalions, matching the existing readiness policy. Empty condition denominators display unavailable.

Strength is total current personnel divided by total maximum personnel. Organisation is the maximum-personnel-weighted mean of each battalion's current/maximum Organisation ratio. Child formation averages and sums of percentages are never used. The selected inspector explains this denominator and shows routed/defeated counts separately.

Available, physically idle, engaged and manual/protected counts are not an exclusive partition. Operational reserves require the retained Reserve role; not fighting does not imply reserve. Reserve availability/commitment and manual priority use the existing diagnostic boundary, exclude off-map units and are labelled separately from battle reserves. Ordinary holding is not blocked.

`oob_panel/model.rs::Catalog` is rebuilt only for structural/effective-membership revisions. A single cached summary batch follows authoritative resource changes, sharing one unit-diagnostic lookup table across rows. Search/filter/expansion builds a visible key list; widgets read cached summaries. The retained row entities survive scrolling and filtering. All browser state, layout, focus, aggregation and diagnostics are client-local.

## Verification and native evidence

Executed successfully:

- `cargo fmt --all -- --check`.
- `rustfmt --edition 2024 --check` directly on all 27 `include!`-loaded Rust files.
- `cargo check --workspace --all-targets`.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`.
- `cargo test --workspace --all-targets`: **1,008 passed**, zero failures (app 385, core 43, mapgen integration 1, simulation 579).
- `cargo build --release -p ech_app --target-dir target/oob-release`.
- Native release executable with `ECH_OOB_PROBE=1`: exit 0; six captures inspected, not inferred from compilation.
- `git diff --check`: passed; existing CRLF normalization notices only.

The new focused browser tests cover independent and deep Army/Corps hierarchies, unique attachment/HQ aggregation, shared command hosts, name/designation search and contextual ancestors, empty results, explicit filtered collapse, statistics/cache stability, retained row entities, selection reveal, removed references, absent HQs, keyboard text capture, tree navigation, pointer boundaries and unchanged authoritative state. Existing readiness tests cover unequal condition weights. Real ECS input tests supply keyboard events; the screenshot probe sets presentation states programmatically. This is not a claim of physical keyboard/mouse end-to-end automation.

To reproduce the native capture run in PowerShell:

```powershell
cargo build --release -p ech_app --target-dir target/oob-release
$env:ECH_OOB_PROBE='1'
& .\target\oob-release\release\ech_app.exe
Remove-Item Env:ECH_OOB_PROBE
```

The probe writes PPM screenshots and CSV into `target/oob-command-browser`, then exits. Committed-to-workspace evidence below uses lossless PNG conversions. No repository commit was made.

### Native screenshots

The two before images are retained real captures from the preceding battle-interface baseline. The six after images were captured from this final release build on 18 September 2026, with the battle inspector open throughout. Inspected opaque surfaces against light/dark terrain, full-name tooltips, longer labels, focus versus selection, search context, empty results, four-unit stack and panel/toolbar separation.

- Before: [1920x1080](../artifacts/oob-command-browser/before-1920.png), [1366x768 with increased scale](../artifacts/oob-command-browser/before-1366-scale125.png).
- After: [expanded browser, 1920x1080](../artifacts/oob-command-browser/after-01-browser.png), [search and ancestry](../artifacts/oob-command-browser/after-02-search.png), [empty results and selection reveal](../artifacts/oob-command-browser/after-03-empty.png).
- After: [1366x768](../artifacts/oob-command-browser/after-04-1366.png), [1366x768 with increased scale and combat filter](../artifacts/oob-command-browser/after-05-1366-scale125.png), [explicit debug scope and full tooltip](../artifacts/oob-command-browser/after-06-debug.png).

### Release measurements

Hardware: AMD Ryzen 9 5900X (12 cores / 24 logical processors), Radeon RX 6900 XT (driver 32.0.21043.1005), 32 GB RAM, Windows 10 Pro 10.0.19045. Continuous rendering, AutoNoVsync; 120 warmup frames and 300 measured frames per case, using Bevy real frame delta. These are frame-time samples, not isolated GPU/UI timings or a before/after speedup claim.

All cases use the same camera zoom 0.7, frozen actual battle at tick 51, 78 units, one engagement and a four-unit capacity stack. Battle overlay and inspector are enabled in every case. The existing responsive scaling produces actual UI scale 0.75 at 1366x768 for configured scale 1, and 0.9375 for configured scale 1.25. No compilation or test process ran concurrently with this final probe.

| Case | Mean ms | p50 ms | p95 ms | p99 ms |
| --- | ---: | ---: | ---: | ---: |
| Expanded 1920 | 3.9552 | 3.8853 | 4.5514 | 5.4304 |
| Search 1920 | 4.7637 | 4.6444 | 6.0941 | 6.5031 |
| Empty 1920 | 4.1073 | 4.0502 | 4.7170 | 5.8134 |
| Expanded 1366 | 4.5526 | 4.0781 | 6.5744 | 6.9626 |
| Combat filter 1366 / 125% | 3.9325 | 3.8892 | 4.6223 | 5.1636 |
| Debug / tooltip 1920 | 3.9945 | 3.8942 | 4.7319 | 5.5293 |

[Raw frame CSV](../artifacts/oob-command-browser/frame-times.csv) and [native probe log](../artifacts/oob-command-browser/native-probe.log). All six cases retain 710 UI nodes and 1,728 total entities. The browser catalog has 110 entries and finished with 17 visible keys; only the bounded viewport row pool is rendered. Across all six paused cases it performed **one structural build and one summary batch**. The probe reported exact full authoritative battle-state equality `true`, and recorded unchanged simulation work diagnostics.

Limitations: these samples exercise the existing 78-unit scenario, not a synthetic thousand-unit tree or active-planner throughput. The sandbox has no fixed active player; Side A is an explicit default viewing scope. Search supports append/backspace/clear rather than a complete platform text editor. One Winit cursor-position error was logged by the probe's synthetic tooltip setup (Windows reported error 0); capture, rendering, authoritative equality and clean exit still completed. The normal browser does not move the OS cursor.


## Files changed for this task

- `crates/ech_app/src/oob_panel.rs`: structured retained UI, focus/input, paging, reveal, selection and locate integration.
- `crates/ech_app/src/oob_panel/model.rs` (new): stable effective tree, unique summaries and contextual filtering.
- `crates/ech_app/src/oob_panel/tests.rs` (new): model, real ECS input, selection, cache and retained-widget regressions.
- `crates/ech_app/src/operational_ui.rs`: readable formation details, explicit aggregation/host/commitment information, stale formation cleanup and bundled inspector font.
- `crates/ech_app/src/ui_theme.rs`: browser-owned keyboard capture through the existing shared input boundary.
- `crates/ech_app/src/battle_probe.rs`: opt-in OOB visual/measurement cases using the existing unchanged battle fixture and authoritative-equality check.
- `assets/fonts/NotoSans.ttf`, `assets/fonts/OFL-NotoSans.txt`, `assets/fonts/README.md` (new): bundled face, redistribution license and provenance.
- `docs/oob-command-browser-v1.md` (new): this audit, interaction guide and verification report.
- `artifacts/oob-command-browser/` (new): before/after native images and measurement CSV.

Other dirty files belong to the preserved First Playable Battle baseline; they were not reset or included in an automatic commit.
