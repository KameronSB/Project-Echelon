# Project Echelon

Project Echelon is the development name for a top-down 3D operational wargame written in Rust. Authoritative game logic is kept independent of its Bevy presentation layer.

The public title is undecided. Current candidates are:

- Iron Echelon
- Echelon: Iron Front

These candidates are provisional and are not used in package names, stable APIs, save formats, or asset formats.

## Current status

The repository currently contains:

- A four-crate Cargo workspace with a committed dependency lockfile.
- Engine-independent micro-hex coordinates with full-range `u64` distance, checked and stably ordered neighbour/ring/radius enumeration, exact integer-rounded lines, and serialization.
- An exact deterministic partition of micro hexes into 61-cell, radius-4 macro regions, with checked coordinate-producing APIs at `i32` boundaries.
- An authoritative `ech_core` micro-hex map with ordered unique tiles, minimal terrain classes, fixed-point elevation, traversability, and a deterministic radius-10 synthetic-map generator.
- A pure-Rust `ech_sim` runtime layer with stable unit and formation identities, typed deterministic stack capacity/load/cost queries, a validated flat authoritative Order of Battle, deterministic weighted movement planning, and authoritative replace/append/clear/group-area waypoint commands with explicit results. Movement-plan history remains queryable while a separate ordered active-plan index keeps fixed-tick work proportional to live plans.
- Authoritative adjacent-only attack commands using exact stable-`UnitId` snapshots, monotonically allocated `CombatId` values, direct one-combat-per-target indexing, multi-axis active/reserve participation, one-hour deterministic integer combat pulses, retreat/defeat, and capacity-safe automatic advance.
- One authoritative read-only attack-eligibility query shared by preview and command validation, with structured rejection reasons for disposition, Organisation, engagement, target, adjacency, authority, and participation capacity.
- Deterministic post-combat Organisation recovery over four-tick hourly pulses. Active stationary units recover 2 points, routed stationary units recover 4, hostile adjacency applies a 5000-basis-point modifier, and routed survivors reactivate at 25% of maximum Organisation. Moving, engaged, defeated, and zero-Organisation HQ profiles do not recover; Strength never recovers. Recovery-rule replacement validates the complete policy, distinguishes a change from a no-op or rejection, and rebuilds the indexed candidate set when accepted.
- Authoritative per-coordinate Neutral/Controlled territorial state with stable iteration and focused revision. All runtime coordinate entry shares one cause-aware occupancy/contact/control boundary: organised combat Battalions claim neutral or hostile territory when legally entering through ordinary movement, group movement, or combat advance; HQs, frontline-deploying units, and retreating Routed units do not. Formation-owned frontlines retain validated reference sectors and derive deterministic effective boundary chains from exact integer corner topology through a rebuildable cache keyed by order, control, and projection-policy revisions. Selected Force, Army, Corps, and Division commands can create a frontline or focus the one they already own; line length is independent of available unit count.
- Every frontline maintains a versioned roster of its commanding formation's current effective operational-descendant combat Battalions, separate from capacity-safe target assignments. Create and explicit edit commands reconcile immediately when applied; control, OOB, readiness, combat, manual-order, and occupancy invalidations reconcile at the next deterministic tick boundary. Existing valid targets and matching routes are retained, while coordinate-indexed capacity and no-route dependencies wake only affected orders. Optional scenario demonstration lines remain available to tests/tools but are disabled in normal startup so they cannot silently claim a formation or its battalions.
- A Bevy 0.19 presentation prototype showing a radius-10 map of 331 raised flat-top hexes.
- `ech_app` converts authoritative fixed-point elevations into Bevy world heights, then renders deterministic plains, hills, and mountains with shared materials, lighting, and an angled orthographic camera.
- Operational-map camera controls for panning, zooming, rotating, immediately changing the viewing angle, dragging, and resetting the view, with bounded configuration and an effective camera floor at least 0.5 world units above the highest synthetic terrain.
- Twelve lightweight counters derived from authoritative units: eight enlarged infantry battalions place `II` inside the upper opening of their crossed infantry mark; two Regiment HQs use `HQ` plus `III`; and two Division HQs use `HQ` plus `XX`. Faction colours remain unchanged, symbol meshes are shared, and data-only formations create no map entities.
- Height-aware mouse hover, click, Shift-click, and drag-box selection against authoritative raised tile tops, with sorted same-faction unit selection, distinct tile/unit highlights, and development coordinate, elevation, and unit readouts.
- A command-oriented, collapsible OOB browser showing Force, Army, Corps, Division, and independently commandable formations, with a separate formation inspector, explicit descendant-unit selection, independent HQ selection, cached viewport rows, and `O` visibility control.
- A dark operational shell with the OOB at upper-left, the clock at upper-right, a themed lower-left inspector with neutral reusable portrait geometry and readiness bars, and a contextual lower-centre toolbar made from reusable interactive buttons. One client-local UI-scale boundary converts viewport and camera-projection pixels into authored Bevy UI coordinates for every manual hit region; presentation responds consistently to 720p, 1080p, and 4K-class viewports. There is deliberately no minimap.
- A 24-game-hour reachable-area display and stable route preview using authoritative 15-minute travel ticks. Validated, persistent batched route layers show connected waypoint plans without uploading empty meshes: the selected route is strongest and other locally commandable active legs remain subdued after deselection. Both factions are locally commandable in the provisional sandbox; a future ownership/intelligence policy can narrow visibility.
- A deterministic continuous simulation clock with a provisional `1 January 1935, 00:00` epoch, a 15-minute authoritative tick, pause/resume controls, five selectable speeds, a fixed-step real-time accumulator with a per-frame catch-up cap, and a compact top-right clock interface.
- An offline map-generation placeholder; GIS generation and ingestion are not implemented.
- Automated tests cover deterministic coordinates and map generation, OOB and operational membership, indexed movement/combat/recovery scheduling, unified entry and territorial capture, frontline projection/deployment/retry policy, active-tool ownership, scaled UI hit regions, generated-mesh lifecycles, clock controls, and the map-generator command. Graphical appearance and native pointer interaction still require manual verification.

## Workspace

- `ech_core`: authoritative, deterministic domain code with no Bevy dependency, including the current synthetic map generator and map state.
- `ech_sim`: authoritative, deterministic runtime game and unit state with no Bevy dependency; it depends only on `ech_core` and `serde`.
- `ech_app`: Bevy-based 3D presentation and platform integration; it converts authoritative map and unit state into Bevy entities.
- `ech_mapgen`: offline map-generation tooling; currently a successful placeholder command.

Dependency flow is one-way: `ech_mapgen` and `ech_sim` depend on `ech_core`; `ech_app` depends on `ech_core` and `ech_sim`. `ech_core` and `ech_sim` remain independent of Bevy and presentation crates.

See [Architecture](docs/architecture.md) for the current technical boundaries and [Prototype scope](docs/prototype-scope.md) for implemented and deferred work.

## Running Project Echelon

Install Rust 1.95 or newer with Cargo, then run commands from the repository root (the directory containing this README and the root `Cargo.toml`). Cargo uses the checked-in `Cargo.lock`; a first build may take several minutes while dependencies compile.

### Launch the 3D map prototype

```bash
cargo run -p ech_app
```

This builds and runs the Bevy presentation application. It opens a window titled `Project Echelon` and renders the complete synthetic radius-10 micro-hex map plus eight battalion, two Regiment-HQ, and two Division-HQ counters. The display includes deterministic elevation, plains/hills/mountains, lighting, and an angled orthographic camera.

For 4K graphical testing on Windows, prefer a native Windows checkout and a release build so Bevy can use the hardware GPU directly. Bevy/wgpu normally chooses an available hardware backend automatically; a normal native-Windows launch does not guarantee DX12:

```powershell
cargo run --release -p ech_app
```

To request DX12 explicitly for a PowerShell session, set `WGPU_BACKEND` before launching, then remove it after the application exits:

```powershell
$env:WGPU_BACKEND = "dx12"
cargo run -p ech_app
Remove-Item Env:WGPU_BACKEND
```

If Bevy reports `llvmpipe` or warning B0006, it is using CPU software rendering rather than the GPU. This can be especially slow at fullscreen 4K even when a smaller window feels responsive.

Bevy error B0001 reports overlapping mutable ECS queries and is not a Vulkan or graphics-driver failure. Project Echelon's combat presentation uses explicit reciprocal `With`/`Without` filters for its batched-arrow and detail-panel queries; a headless application-update test validates that the system can be initialized without a query conflict.

Camera controls:

- `W`, `A`, `S`, and `D`: pan relative to the current view.
- Mouse wheel: zoom in and out.
- `Q` and `E`: rotate around the viewed map point.
- Hold `R`: immediately make the viewing angle steeper and more top-down.
- Hold `F`: immediately make the viewing angle shallower.
- Middle-mouse drag: pan by dragging the map.
- `Home`: restore the startup view.

The optional `F3` development overlay reports camera pitch and other technical diagnostics. Pitch is clamped from 25 degrees to 75 degrees; startup and `Home` reset use the configured maximum.

Selection controls:

- Move the pointer over the map: highlight the nearest in-bounds micro hex in gold.
- Left click an occupied hex: select both the hex and its authoritative occupant; the counter receives a yellow highlight.
- Friendly stacks hold four provisional stack points in stable `UnitId` order; both Battalions and HQs currently cost one point. Enemy co-occupancy is prohibited. One representative counter is rendered, prioritising selected units, then the primary selection, combat units, HQs, and stable `UnitId`; stacks show a pale high-contrast black `load/capacity` badge. The stack tray retains every occupant for explicit selection.
- Left click an empty valid hex: select the hex and clear unit selection.
- Shift-left-click a same-faction unit: add or remove it without disturbing the rest of the selection. Opposing factions never coexist in one selection.
- Drag with the left button and release: select projected on-map counters inside the box. Shift-drag adds matching same-faction units. Small pointer motion remains a click.
- Move or click beyond the generated radius-10 map: reject the coordinate; clicking clears the selection.
- Press `F3` to show or hide selected-coordinate, unit, camera, route, and command diagnostics.

Order of Battle controls:

- Press `O` to show or hide the OOB panel.
- Click the disclosure area on a formation row to expand or collapse it.
- Command mode follows the current operational hierarchy and normally shows Force, Army, Corps, Division, and independently commandable subordinates. Use the header's `[DETAIL]` control for the full administrative hierarchy.
- Click a formation label to select and inspect that formation. This does not alter selected units or issue a command.
- For a selected Force, Army, Corps, or Division, `Front Line` begins drawing when that formation has no order; when it already owns one, the same button focuses the committed line for inspection, editing, or deletion. Deselecting that line returns to the formation commands.
- Use `Select combat units` in the formation toolbar to replace unit selection with deterministic descendant battalions.
- Click a formation's `[HQ]` area to select its on-map HQ independently. HQ selection does not change formation selection, and selecting descendants does not implicitly include the HQ.
- Selecting an HQ, or focusing a formation with an HQ, draws one batched dotted command overlay to the battalions that currently report through that formation. Effective operational parentage is used, so detached Regiments are not shown under their former Division HQ.
- OOB, inspector, toolbar, stack-tray, battle-detail, and clock clicks are consumed by the UI and do not select or order the map beneath them. Native buttons and manual hit regions share the same responsive UI coordinate conversion as their rendered content.

Movement orders:

- Select a unit and choose `Move` to show informational reachability-band outlines at 12 hours (cyan) and 24 hours (amber). These bands do not limit movement orders and disappear when another tool owns input.
- In `Move` mode, hover a reachable coordinate to preview a raised deterministic arrow route and display its travel ticks plus formatted game hours/minutes.
- In `Move` mode, hover an occupied, invalid, or unreachable coordinate to receive an unavailable indication instead of a false route.
- In `Move` mode, right-click any reachable valid empty coordinate on the loaded map to replace the remaining plan; Shift-right-click appends another waypoint without a 24-hour distance cap. Later legs are calculated only when needed.
- The selected unit shows its complete connected waypoint chain: the stored active leg is authoritative, while later display legs are cached advisory paths. Other locally controlled active orders retain subdued active-leg arrows after deselection. Both sides are locally controlled in this sandbox; multiplayer ownership and intelligence filtering remain deferred.
- With multiple selected units, right-click sends one stable-`UnitId` group-area intent; Shift-right-click appends per-unit waypoints. The authoritative expansion uses bounded target rings, temporary command-local stack slots, deterministic constrained-first assignment, and may return partial success. Selected formation descendants exclude HQs unless the HQ is explicitly selected.
- Unit commands use one exclusive client-local map tool. `Move` owns only movement preview and movement/group right-click; `Attack` owns only attack preview and attack right-click; `None`, Front Line Draw, and Front Line Edit own neither. Selecting another map unit clears the previous tool, including Shift-additive selection. Invalid Attack targets show the shared authoritative rejection reason and queue no empty command. Eligible selected Infantry Battalions create or join the target's existing combat; HQs are rejected. Six active attackers, four active defenders, and four active attackers per direction are provisional limits, with excess eligible units held in deterministic reserve. Active-combat arrows and already-issued movement routes remain status presentation in every tool.
- Each active engagement has one terrain-anchored `A#/D#` battle marker. Clicking it opens a client-local details panel with close and pin controls. Unpinned completed results remain for three real seconds; pinned results remain until closed. Marker and panel input is consumed before ordinary map commands, while Front Line Draw/Edit owns its pointer and deliberately ignores combat markers.
- Stack, selection, formation, and combat-group inspectors derive integer personnel and maximum-Strength-weighted Organisation readiness. HQs and defeated units do not contribute, routed units remain explicit, equipment is unavailable, and effective readiness currently equals personnel readiness.
- Low-opacity blue/red batched overlays derive from authoritative control without replacing terrain materials. A separate thin line uses the authoritative canonical shared-edge query and remains visible even without an order. Committed frontlines render their effective current-boundary chain as a thick faction-backed rail with repeated friendly-facing teeth, remain offset toward the owning side, and are hit-tested through that effective geometry. `FrontLineCoverageLevel` reports organised combat Battalions currently associated with the order per distinct frontage microhex: blue for at least two, green for at least one, yellow for at least three quarters, orange for at least half, and red below half. The numerator is roster readiness, not immediate deployability: an organised engaged or manually overridden member, or one without a current target, still counts. Colours never limit drawing or override stack capacity.
- Select an independently commandable formation with a valid HQ/command host, then use the `Front Line` toolbar button. If the formation already owns a line, the button focuses it directly; otherwise it starts drawing. Left-click/drag across valid control-boundary edges; skipped connected edges are filled deterministically. Release samples the final pointer coordinate, and an invalid final extension remains visibly unconfirmable. Press Enter or `Confirm` to queue the valid reference command; Escape or `Cancel` discards the client-local preview. Edit starts from stored reference intent, and its first valid new stroke replaces that client preview so even an unresolved sector can be redrawn.
- When a create or explicit edit command is applied, it immediately reconciles current effective operational descendants, spreads eligible combat Battalions across distinct friendly frontage hexes before stacking, and queues ordinary movement constrained to friendly control. Later control changes reproject the effective line immediately from authoritative revisions, while resulting target stretch/rebalance occurs at the next deterministic tick boundary without rewriting reference intent. Engaged or Routed units remain visibly associated with a resolved order but may have no target or movement plan until existing combat/readiness rules permit deployment. An unresolved line preserves its reference intent for edit/delete, clears its current deployment roster, assignments, exclusive claims, and owned movement, and issues no new movement; another resolved overlapping order may therefore claim an eligible Battalion.
- Defeated, out-of-roster, and invalid-owner cases remain unavailable until order or membership state changes. `NoCapacity`, temporary `NoRoute`, engagement, routing, and direct/group movement overrides are transient: focused occupancy, reservation, combat, readiness, membership, geometry, and control invalidations retry only affected lines at a deterministic tick boundary. An idle settled line is not retried every tick.
- Separate formation-owned orders may overlap the same physical sector; they are not merged or jointly owned. Each Battalion has at most one responsible order. Overlapping operational rosters and spatial reservations prefer the deeper current effective formation, then the lower stable frontline order ID. Sharing a sector therefore uses separate orders; manual cross-formation assignment to one order remains deferred. Frontlines never automate attacks.
- Clicking an HQ counter still selects the HQ `UnitId`; its inspector identifies the commanded formation and the `Select commanded formation` button changes only client-local formation focus. Every toolbar click prints a development diagnostic to the terminal, including the selected inspector unit and formation for Front Line activation.
- Press `H` to clear the remaining plan without changing the unit's authoritative hex.
- The latest explicit selection owns one context: Hidden, Unit, Formation, Frontline, Combat, Frontline Drawing, or Frontline Editing. The contextual toolbar shows Move, Attack, and Halt for unit selection; Select combat units and the create-or-focus Front Line action for formation selection; Edit/Delete/Deselect for a committed frontline; and Confirm/Cancel while drawing or editing. A formation-focused frontline preserves its owning formation selection so Deselect returns to that formation. Delayed hover tooltips describe enabled actions and typed disabled reasons, and hidden toolbar nodes do not capture map input.
- Left click retains the existing hex/unit-selection behavior and does not itself issue an order.

Simulation clock:

- The application starts paused at `1 January 1935, 00:00` with Speed 1 selected.
- The top-right strip shows the current date, 24-hour time, paused/running state, and selected speed level, plus clickable `[-] [Pause/Resume] [+]` and `1 2 3 4 5` controls.
- `Space`: pause or resume. `Minus`: decrease selected speed. `Plus`/`Equals`: increase selected speed. `1` through `5`: select Speed 1 through Speed 5.
- The provisional speeds advance `1, 4, 12, 32, and 96` authoritative ticks per real second; with a 15-minute tick this is `15 minutes, 1 hour, 3 hours, 8 hours, and 24 hours` of in-game time per real second.
- Changing speed while paused does not resume time. Speed does not wrap below Speed 1 or above Speed 5.
- Authoritative time advances only in whole 15-minute ticks; frame delta is never passed into the simulation. A per-frame cap limits catch-up after a stall, and retained excess time is preserved for later frames (clamped only to prevent a permanent spiral).
- Each authoritative tick advances the clock, refreshes operational-boundary state, reconciles pending frontlines, processes the ordered active-movement and due-combat indexes, refreshes recovery eligibility for changed units, and processes only due indexed Organisation-recovery candidates. Every fourth tick, reserves are validated/promoted, combat applies simultaneous deterministic integer loss budgets, and eligible stationary units recover Organisation. Two, three, and four-or-more active axes add provisional 10%, 20%, and 30% integer attack pressure. Routed defenders retreat only to friendly-controlled legal hexes and never capture; if none exists they are defeated. Organised advance-eligible attackers enter the vacated target through the same capture boundary used by movement, ranked by primary axis, Organisation, Strength, then stable ID, never exceeding stack capacity. Combat finalisation clears target, active-ID, and every participant engagement index while retaining history.
- Gameplay input from the map, toolbar, keyboard, and frontline tools queues after the current frame's authoritative phase and is applied together at the next deterministic command boundary, before that boundary's fixed-tick advancement. Clock pause/speed controls remain immediate client-local presentation state. Paused time accepts gameplay commands but processes no movement progress.
- Clicking the clock controls does not select the map beneath the UI.

Picking constructs a Bevy cursor ray, derives a small bounded coordinate corridor through the map's authoritative elevation range, and tests only those raised hexagonal top surfaces. The same UI-scale context converts cursor, camera-projected marker, drag-box, and panel coordinates before hit testing. Click selection performs one authoritative occupancy lookup for the picked coordinate. Box selection projects on-map unit positions only when a drag completes, so it does not scan units every frame. Movement and OOB queries are read-only; Bevy only displays their ordered results. These systems use no physics engine, per-tile or per-unit colliders, GPU readback, or picking plugin. Close the window normally, or press `Ctrl+C` in the terminal, to stop the application. A working graphical environment and graphics adapter are required.

### Run the map-generation placeholder

```bash
cargo run -p ech_mapgen
```

This runs the offline map-generation binary. It reports that Project Echelon GIS generation is not implemented and exits successfully; it does not create map data.

### Test only the authoritative core

```bash
cargo test -p ech_core
```

This runs the micro-coordinate and macro-partition tests without launching Bevy.

### Verify the whole workspace

```bash
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-targets
```

These commands, in order:

1. Check Rust formatting without modifying files.
2. Type-check every workspace crate and target.
3. Run Clippy across all targets and fail on warnings.
4. Run all workspace tests.

### Test the pure-Rust simulation layer

```bash
cargo test -p ech_sim
```

This tests stable unit and formation identity, OOB validation and effective operational traversal, occupancy and authoritative entry, indexed movement/combat/recovery scheduling, territorial control, frontline projection/deployment/retry behavior, route outcomes, and deterministic tie-breaking without launching Bevy.

## Deliberately not implemented

The current slice does not include runtime OOB editing, operational-assignment mutation commands, command bonuses, support attacks, joint ownership of one frontline order, manual cross-formation assignment into one order, offensive lines, attack or battle-plan automation, detailed frontage combat effects, artillery, armour modelling, entrenchment, leaders, fog of war, smooth interpolation, AI, alternating turns, zones of control, roads, railways, weather, objectives, victory, supply, economics, technology, diplomacy, equipment inventories, naval or air systems, GIS ingestion, imported terrain, save files, physics, network transport, final artwork, or final public branding. Frontline deployment is deliberately limited to deterministic defensive positioning through existing legal movement; same-sector cooperation uses separate formation-owned orders.
